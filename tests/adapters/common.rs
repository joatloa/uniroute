//! What every adapter has to do, checked over a real connection.

use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, Payload, PayloadTooLarge, Router, UnirouteError,
    extract::{Extract, Json},
};

// -------------------- Types --------------------

/// Takes the body as it is.
struct Body(Payload);

impl Extract for Body {
    type Error = UnirouteError;
    type Future = std::future::Ready<Result<Self, UnirouteError>>;

    fn extract(_: &HttpRequest, payload: &mut Payload) -> Self::Future {
        use http_body_util::{BodyExt, Empty};

        let empty = Empty::<bytes::Bytes>::new().map_err(|never| match never {});
        std::future::ready(Ok(Self(std::mem::replace(payload, Box::pin(empty)))))
    }
}

// -------------------- Router --------------------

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
            endpoint(Method::GET, "/connection").handler(|request: HttpRequest| async move {
                let connection = request.connection_info();
                assert_eq!(connection.peer_addr, request.peer_addr());
                format!(
                    "{} {} {}",
                    connection.scheme.unwrap(),
                    connection.local_addr.unwrap().port(),
                    connection.peer_addr.unwrap().ip(),
                )
            }),
            endpoint(Method::POST, "/json")
                .handler(|Json(text): Json<String>| async move { text.len().to_string() }),
            endpoint(Method::POST, "/ignore").handler(|| async { "ignored" }),
            // Answers while it is still reading.
            endpoint(Method::POST, "/stream")
                .body_limit(usize::MAX)
                .handler(|Body(body): Body| async move { HttpResponse::Ok().streaming(body) }),
        ])
        .unwrap()
}

// -------------------- Checks --------------------

/// `large` is a body size that the server's own limits allow.
pub async fn check(port: u16, large: usize) {
    let client = reqwest::Client::new();
    let url = |path: &str| format!("http://127.0.0.1:{port}{path}");
    let post = |path: &str, body: Vec<u8>| client.post(url(path)).body(body).send();
    let json = |bytes: usize| format!("\"{}\"", "x".repeat(bytes - 2)).into_bytes();

    // ----- Connection
    let response = client.get(url("/connection")).send().await.unwrap();
    assert_eq!(
        response.text().await.unwrap(),
        format!("http {port} 127.0.0.1")
    );

    // ----- Head
    let response = client.head(url("/connection")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(response.bytes().await.unwrap().is_empty());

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
