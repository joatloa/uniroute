use uniroute::{Endpoint, Method, Router, StatusCode, test};

// -------------------- Handler Invocation --------------------

#[tokio::test]
async fn supports_zero_argument_handler() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "zero" }),
        )
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"zero");
}

#[tokio::test]
async fn supports_request_extractor_handler() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|req: uniroute::HttpRequest| async move { req.path().to_owned() }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.unwrap().as_ref(), b"/");
}

#[tokio::test]
async fn supports_tuple_extractors() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/tuple").method(Method::GET).handler(
            |(method, req): (http::Method, uniroute::HttpRequest)| async move {
                format!("{} {}", method, req.path())
            },
        ))
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/tuple"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"GET /tuple");
}

#[tokio::test]
async fn handler_can_return_response_builder_output() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn supports_twelve_extractor_arguments() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/many").method(Method::GET).handler(
            |a: http::Method,
             b: http::Method,
             c: http::Method,
             d: http::Method,
             e: http::Method,
             f: http::Method,
             g: http::Method,
             h: http::Method,
             i: http::Method,
             j: http::Method,
             k: http::Method,
             l: http::Method| async move {
                [a, b, c, d, e, f, g, h, i, j, k, l].len().to_string()
            },
        ))
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/many"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"12");
}
