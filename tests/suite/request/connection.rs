use std::net::SocketAddr;

use http::uri::Scheme;
use uniroute::{ConnectionInfo, Endpoint, HttpRequest, Method, Router, test};

use crate::support::inspect;

// -------------------- Authority --------------------

#[tokio::test]
async fn authority_has_one_form() {
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |request: HttpRequest| async move {
                match request.authority() {
                    Some(authority) => {
                        format!("{} {:?}", authority.host(), authority.port_u16())
                    }
                    None => "none".to_owned(),
                }
            },
        ))
        .unwrap();

    for (uri, host, expected) in [
        ("/", Some("example.com:8080"), "example.com Some(8080)"),
        ("/", Some("example.com"), "example.com None"),
        ("/", Some("[::1]:80"), "[::1] Some(80)"),
        ("/", Some("user@example.com"), "none"),
        ("/", Some("not a host"), "none"),
        ("/", None, "none"),
        (
            "http://uri.example:81/",
            Some("header.example"),
            "uri.example Some(81)",
        ),
    ] {
        let mut request = test::TestRequest::get().uri(uri);
        if let Some(host) = host {
            request = request.insert_header(("host", host));
        }
        let body = test::call_and_read_body(&router, request).await.unwrap();
        assert_eq!(body, expected, "{uri} {host:?}");
    }
}

#[tokio::test]
async fn host_includes_the_port() {
    for (uri, header, expected) in [
        ("/", Some("example.com:8080"), Some("example.com:8080")),
        ("/", Some("example.com"), Some("example.com")),
        ("/", None, None),
        // The URI takes precedence, and its credentials are left out.
        (
            "http://uri.example:81/",
            Some("header.example"),
            Some("uri.example:81"),
        ),
        ("http://user:pass@uri.example/", None, Some("uri.example")),
    ] {
        // ----- Setup
        let mut request = test::TestRequest::get().uri(uri);
        if let Some(header) = header {
            request = request.insert_header(("host", header));
        }

        // ----- Execute Request
        let host = inspect(request, |request| format!("{:?}", request.host())).await;

        // ----- Verify Host
        assert_eq!(host, format!("{expected:?}"), "{uri} {header:?}");
    }
}

// -------------------- Scheme --------------------

#[tokio::test]
async fn scheme_is_taken_from_the_uri_only() {
    for (uri, expected) in [
        ("/", "None false"),
        ("http://example.com/", r#"Some("http") false"#),
        ("https://example.com/", r#"Some("https") true"#),
    ] {
        // ----- Setup
        let connection = ConnectionInfo::new().with_scheme(Scheme::HTTPS);
        let request = test::TestRequest::get().uri(uri).extension(connection);

        // ----- Execute Request
        let scheme = inspect(request, |request| {
            format!("{:?} {}", request.scheme(), request.is_secure())
        })
        .await;

        // ----- Verify Scheme
        assert_eq!(scheme, expected, "{uri}");
    }
}

// -------------------- Connection Info --------------------

#[tokio::test]
async fn connection_info_falls_back_to_the_request_head() {
    // ----- Setup
    let peer: SocketAddr = "10.0.0.1:1000".parse().unwrap();
    let request = test::TestRequest::get()
        .uri("https://example.com/")
        .peer_addr(peer);

    // ----- Verify Connection
    inspect(request, move |request| {
        let expected = ConnectionInfo::new()
            .with_scheme(Scheme::HTTPS)
            .with_peer_addr(peer);
        assert_eq!(request.connection_info(), expected);
        assert_eq!(request.peer_addr(), Some(peer));
        String::new()
    })
    .await;
}

#[tokio::test]
async fn connection_info_prefers_the_extension() {
    // ----- Setup
    let connection = ConnectionInfo::new()
        .with_scheme(Scheme::HTTPS)
        .with_local_addr("127.0.0.1:443".parse().unwrap())
        .with_peer_addr("10.0.0.2:2000".parse().unwrap());
    let request = test::TestRequest::get()
        .uri("http://example.com/")
        .peer_addr("10.0.0.1:1000".parse().unwrap())
        .extension(connection.clone());

    // ----- Verify Connection
    inspect(request, move |request| {
        assert_eq!(request.connection_info(), connection);
        String::new()
    })
    .await;
}
