use uniroute::{Endpoint, HttpRequest, Method, Router, StatusCode, test};

use crate::support::{answer, named};

// -------------------- Dispatch --------------------

#[tokio::test]
async fn dispatches_matching_route() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/hello")
                .method(Method::GET)
                .handler(|| async { "hello" }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/hello"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.unwrap().as_ref(), b"hello");
}

#[tokio::test]
async fn unmatched_path_returns_404() {
    // ----- Setup
    let router = Router::new();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/missing"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

// -------------------- Patterns --------------------

#[tokio::test]
async fn static_and_parameter_patterns_are_separate_in_either_order() {
    for methods in [
        [Method::GET, Method::GET],
        [Method::GET, Method::DELETE],
        [Method::DELETE, Method::GET],
    ] {
        let [parameter, fixed] = methods;
        let mut endpoints = [
            (parameter.clone(), "/users/{id}"),
            (fixed.clone(), "/users/me"),
        ];
        for _ in 0..2 {
            let router = Router::new()
                .endpoints(
                    endpoints
                        .iter()
                        .map(|(method, path)| named(method.clone(), path))
                        .collect(),
                )
                .unwrap();

            assert_eq!(
                answer(&router, parameter.clone(), "/users/42").await,
                format!("{parameter} /users/{{id}}")
            );
            assert_eq!(
                answer(&router, fixed.clone(), "/users/me").await,
                format!("{fixed} /users/me")
            );
            if fixed != parameter {
                assert_eq!(answer(&router, fixed.clone(), "/users/42").await, "405");
            }
            endpoints.reverse();
        }
    }
}

// -------------------- Parameters --------------------

#[tokio::test]
async fn parameters_are_percent_decoded() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/items/{id}")
                .method(Method::GET)
                .handler(|request: HttpRequest| async move { request.param("id").unwrap() }),
        )
        .unwrap();

    for (path, expected) in [
        ("/items/42", "42"),
        ("/items/a%20b", "a b"),
        ("/items/caf%C3%A9", "café"),
        // Decoded after matching, so it is still one segment.
        ("/items/a%2Fb", "a/b"),
        // Decoded once.
        ("/items/%2541", "%41"),
        // Only the query uses `+` for a space.
        ("/items/a+b", "a+b"),
        // Not valid UTF-8.
        ("/items/%FF", "%FF"),
    ] {
        // ----- Execute Request
        let value = answer(&router, Method::GET, path).await;

        // ----- Verify Response
        assert_eq!(value, expected, "{path}");
    }
}

#[tokio::test]
async fn catch_all_parameters_span_segments() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/files/{*path}")
                .method(Method::GET)
                .handler(|request: HttpRequest| async move { request.param("path").unwrap() }),
        )
        .unwrap();

    // ----- Verify Responses
    assert_eq!(
        answer(&router, Method::GET, "/files/a/b%20c").await,
        "a/b c"
    );
    assert_eq!(answer(&router, Method::GET, "/files").await, "404");
}
