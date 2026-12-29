use uniroute::{Method, RequestHead, Router, Version, test};

use crate::support::{inspect, named};

// -------------------- Request Head --------------------

#[tokio::test]
async fn exposes_the_request_line_and_headers() {
    // ----- Setup
    let request = test::TestRequest::put()
        .uri("/search?q=rust&page=2")
        .insert_header(("content-type", "text/plain"))
        .insert_header(("content-length", "12"));

    // ----- Verify Request
    inspect(request, |request| {
        assert_eq!(request.method(), Method::PUT);
        assert_eq!(request.uri(), "/search?q=rust&page=2");
        assert_eq!(request.path(), "/search");
        assert_eq!(request.query_string(), "q=rust&page=2");
        assert_eq!(request.version(), Version::HTTP_11);
        assert_eq!(request.content_type(), Some("text/plain"));
        assert_eq!(request.content_length(), Some(12));
        assert_eq!(request.head().method, Method::PUT);
        assert_eq!(request.head().headers(), request.headers());
        String::new()
    })
    .await;
}

#[tokio::test]
async fn missing_or_invalid_metadata_is_empty() {
    // ----- Setup
    let request = test::TestRequest::get().insert_header(("content-length", "many"));

    // ----- Verify Request
    inspect(request, |request| {
        assert_eq!(request.query_string(), "");
        assert_eq!(request.content_type(), None);
        assert_eq!(request.content_length(), None);
        assert_eq!(request.peer_addr(), None);
        String::new()
    })
    .await;
}

#[test]
fn request_heads_can_be_built() {
    // ----- Setup
    let mut head = RequestHead::default();
    head.headers_mut().insert("x-test", "1".parse().unwrap());

    // ----- Verify Head
    assert_eq!(head.method, Method::GET);
    assert_eq!(head.version, Version::HTTP_11);
    assert_eq!(head.headers()["x-test"], "1");
}

// -------------------- Route Match --------------------

#[tokio::test]
async fn match_info_is_available_after_matching() {
    // ----- Setup
    let router = Router::new()
        .endpoint(named(Method::GET, "/users/{id}").middleware(
            |request, payload, next| async move {
                assert_eq!(request.match_pattern().as_deref(), Some("/users/{id}"));
                assert_eq!(request.match_info()["id"], "7");
                assert_eq!(request.param("other"), None);

                let clone = request.clone();
                clone.match_info_mut().insert("id".into(), "8".into());
                assert_eq!(request.param("id").as_deref(), Some("8"));

                next.call(request, payload).await
            },
        ))
        .unwrap()
        .on_request(|request, payload| async move {
            assert_eq!(request.match_pattern(), None);
            assert!(request.match_info().is_empty());
            uniroute::OnRequest::Request { request, payload }
        });

    // ----- Execute Request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/users/7")).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "GET /users/{id}");
}

#[tokio::test]
async fn route_pattern_is_available_in_router_middleware() {
    for (method, path, expected) in [
        (Method::GET, "/users/7", Some("/users/{id}")),
        (Method::GET, "/users/8?a=b", Some("/users/{id}")),
        (Method::DELETE, "/users/7", Some("/users/{id}")),
        (Method::GET, "/users/7/posts", None),
    ] {
        // ----- Setup
        let router = Router::new()
            .endpoint(named(Method::GET, "/users/{id}"))
            .unwrap()
            .middleware(move |request, payload, next| async move {
                assert_eq!(request.route_pattern(), expected);
                assert_eq!(request.match_pattern(), None);
                next.call(request, payload).await
            });

        // ----- Execute Request
        let request = test::TestRequest::get().method(method).uri(path);

        // ----- Verify Response
        assert!(test::call_service(&router, request).await.is_ok());
    }
}
