use uniroute::{Endpoint, HttpResponse, Method, Router, StatusCode, test};

// -------------------- Arguments --------------------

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

// -------------------- Return Values --------------------

#[tokio::test]
async fn handler_can_return_a_response_builder() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(|| async {
            let mut builder = HttpResponse::Created();
            builder.insert_header(("x-test", "1"));
            builder
        }))
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get())
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.headers()["x-test"], "1");
}
