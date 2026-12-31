//! What every adapter has to do.

use bytes::Bytes;
use http_body::Frame;
use http_body_util::StreamBody;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use uniroute::{
    Cookie, Endpoint, HttpRequest, HttpResponse, Method, PayloadTooLarge, Router, UnirouteError,
    extract::{Data, Json},
};

use crate::common::TakePayload;

// -------------------- Tests --------------------

/// Runs every check against the adapter in the current module, which provides
/// `start(Router) -> Server`.
///
/// `$large` is a body size that the server's own limits allow.
macro_rules! adapter_tests {
    ($large:expr) => {
        #[tokio::test]
        async fn translates_requests() {
            let server = start($crate::support::router()).await;
            $crate::support::check_requests(server.port).await;
            server.stop().await;
        }

        #[tokio::test]
        async fn translates_responses() {
            let server = start($crate::support::router()).await;
            $crate::support::check_responses(server.port).await;
            server.stop().await;
        }

        #[tokio::test]
        async fn transfers_bodies() {
            let server = start($crate::support::router()).await;
            $crate::support::check_bodies(server.port, $large).await;
            server.stop().await;
        }

        #[tokio::test]
        async fn survives_aborted_requests() {
            let server = start($crate::support::router()).await;
            $crate::support::check_aborted_requests(server.port).await;
            server.stop().await;
        }

        #[tokio::test]
        async fn broken_responses_are_not_mistaken_for_complete_ones() {
            let server = start($crate::support::failing_router()).await;
            $crate::support::check_broken_responses(server.port).await;
            server.stop().await;
        }

        #[tokio::test]
        async fn unhandled_errors_have_a_status_but_no_details() {
            let server = start($crate::support::failing_router()).await;
            $crate::support::check_errors(server.port).await;
            server.stop().await;
        }
    };
}

// -------------------- Routers --------------------

/// The endpoints that the checks use.
pub fn router() -> Router {
    let endpoint = |method, path: &str| Endpoint::path(path).method(method);

    Router::new()
        .body_limit(1000)
        .on_error(|error: UnirouteError, _: HttpRequest| async move {
            match error.downcast_ref::<PayloadTooLarge>() {
                Some(error) => HttpResponse::PayloadTooLarge().body(error.to_string()),
                None => HttpResponse::BadRequest().body(error.to_string()),
            }
        })
        .endpoints(vec![
            // ----- Requests
            endpoint(Method::GET, "/connection").handler(|request: HttpRequest| async move {
                let connection = request.connection_info();
                assert_eq!(connection.peer_addr, request.peer_addr());
                format!(
                    "{} {} {}",
                    connection.scheme.as_ref().unwrap(),
                    connection.local_addr.unwrap().port(),
                    connection.peer_addr.unwrap().ip(),
                )
            }),
            endpoint(Method::DELETE, "/items/{id}").handler(|request: HttpRequest| async move {
                format!(
                    "{} {} {} {:?} {}",
                    request.method(),
                    request.path(),
                    request.param("id").unwrap(),
                    request.version(),
                    request.query_string(),
                )
            }),
            endpoint(Method::GET, "/tags").handler(|request: HttpRequest| async move {
                let tags: Vec<_> = request
                    .headers()
                    .get_all("x-tag")
                    .iter()
                    .map(|tag| tag.to_str().unwrap().to_owned())
                    .collect();
                tags.join("|")
            }),
            // ----- Responses
            endpoint(Method::GET, "/created").handler(|| async {
                HttpResponse::Created()
                    .insert_header(("x-test", "1"))
                    .cookie(Cookie::new("a", "1"))
                    .cookie(Cookie::new("b", "2"))
                    .body("created")
            }),
            // ----- Bodies
            endpoint(Method::POST, "/json")
                .handler(|Json(text): Json<String>| async move { text.len().to_string() }),
            endpoint(Method::POST, "/ignore").handler(|| async { "ignored" }),
            // Answers while it is still reading.
            endpoint(Method::POST, "/stream")
                .body_limit(usize::MAX)
                .handler(|TakePayload(body): TakePayload| async move {
                    HttpResponse::Ok().streaming(body)
                }),
        ])
        .unwrap()
}

/// A router without an error handler.
pub fn failing_router() -> Router {
    Router::new()
        .endpoint(
            Endpoint::path("/json")
                .method(Method::POST)
                .handler(|_: Json<String>| async { "unreachable" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/missing-data")
                .method(Method::POST)
                .handler(|_: Data<u32>| async { "unreachable" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/broken")
                .method(Method::GET)
                .handler(|| async {
                    let frames = [
                        Ok(Frame::data(Bytes::from_static(b"partial"))),
                        Err(UnirouteError::Body("broken".into())),
                    ];
                    HttpResponse::Ok()
                        .streaming(StreamBody::new(futures_util::stream::iter(frames)))
                }),
        )
        .unwrap()
}

// -------------------- Checks --------------------

pub fn url(port: u16, path: &str) -> String {
    format!("http://127.0.0.1:{port}{path}")
}

pub async fn check_requests(port: u16) {
    let client = reqwest::Client::new();

    // ----- Connection
    let response = reqwest::get(url(port, "/connection")).await.unwrap();
    assert_eq!(
        response.text().await.unwrap(),
        format!("http {port} 127.0.0.1")
    );

    // ----- Request line
    let request = client.delete(url(port, "/items/a%20b?q=1%202"));
    let response = request.send().await.unwrap();
    assert_eq!(
        response.text().await.unwrap(),
        "DELETE /items/a%20b a b HTTP/1.1 q=1%202"
    );

    // ----- Repeated headers
    let request = client
        .get(url(port, "/tags"))
        .header("x-tag", "a")
        .header("x-tag", "b");
    let response = request.send().await.unwrap();
    assert_eq!(response.text().await.unwrap(), "a|b");
}

pub async fn check_responses(port: u16) {
    let client = reqwest::Client::new();

    // ----- Head and repeated headers
    let response = reqwest::get(url(port, "/created")).await.unwrap();
    let cookies: Vec<_> = response.headers().get_all("set-cookie").iter().collect();
    assert_eq!(response.status(), 201);
    assert_eq!(response.headers()["x-test"], "1");
    assert_eq!(cookies, ["a=1", "b=2"]);
    assert_eq!(response.text().await.unwrap(), "created");

    // ----- HEAD
    let response = client.head(url(port, "/connection")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(response.bytes().await.unwrap().is_empty());

    // ----- Unmatched requests
    let response = reqwest::get(url(port, "/missing")).await.unwrap();
    assert_eq!(response.status(), 404);
    let response = client.put(url(port, "/created")).send().await.unwrap();
    assert_eq!(response.status(), 405);
    assert_eq!(response.headers()["allow"], "GET, HEAD");
}

pub async fn check_bodies(port: u16, large: usize) {
    let client = reqwest::Client::new();
    let post = |path: &str, body: Vec<u8>| client.post(url(port, path)).body(body).send();
    let json = |bytes: usize| format!("\"{}\"", "x".repeat(bytes - 2)).into_bytes();

    // ----- Body limit
    let response = post("/json", json(1000)).await.unwrap();
    assert_eq!(response.text().await.unwrap(), "998");
    let response = post("/json", json(1001)).await.unwrap();
    assert_eq!(response.status(), 413);
    assert_eq!(
        response.text().await.unwrap(),
        "the request body is larger than 1000 bytes"
    );
    let response = post("/ignore", json(1001)).await.unwrap();
    assert_eq!(response.text().await.unwrap(), "ignored");

    // ----- Streaming
    let body: Vec<u8> = (0..large).map(|n| (n % 251) as u8).collect();
    let response = post("/stream", body.clone()).await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(response.bytes().await.unwrap() == body);

    // The connections are still usable.
    let response = post("/json", json(10)).await.unwrap();
    assert_eq!(response.text().await.unwrap(), "8");
}

pub async fn check_aborted_requests(port: u16) {
    // ----- Send part of the body
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = "POST /json HTTP/1.1\r\nhost: localhost\r\ncontent-length: 100\r\n\r\n\"part";
    stream.write_all(request.as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();

    // ----- Verify Response
    // The server may answer or just close the connection.
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response).await;
    assert!(!response.starts_with(b"HTTP/1.1 200"));

    // ----- Verify Server
    let response = reqwest::get(url(port, "/created")).await.unwrap();
    assert_eq!(response.status(), 201);
}

pub async fn check_errors(port: u16) {
    for (path, status) in [("/json", 400), ("/missing-data", 500)] {
        let request = reqwest::Client::new()
            .post(url(port, path))
            .body("not json");
        let response = request.send().await.unwrap();

        // The error is not shown to the client.
        assert_eq!(response.status(), status, "{path}");
        assert!(!response.text().await.unwrap().contains("error:"));
    }
}

pub async fn check_broken_responses(port: u16) {
    // ----- Execute Request
    // The error may come before the head has been received.
    let response = async { reqwest::get(url(port, "/broken")).await?.bytes().await };

    // ----- Verify Response
    assert!(response.await.is_err());

    // ----- Verify Server
    let response = reqwest::get(url(port, "/missing")).await.unwrap();
    assert_eq!(response.status(), 404);
}
