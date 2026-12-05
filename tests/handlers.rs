mod common;

use actix_web::{http::StatusCode, test};
use http::Method;
use uniroute::{Endpoint, Router};

// -------------------- Handler Invocation --------------------

#[actix_web::test]
async fn supports_zero_argument_handler() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "zero" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"zero");
}

#[actix_web::test]
async fn supports_request_extractor_handler() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|req: uniroute::HttpRequest| async move { req.path().to_owned() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.as_ref(), b"/");
}

#[actix_web::test]
async fn supports_tuple_extractors() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/tuple").method(Method::GET).handler(
            |(method, req): (http::Method, uniroute::HttpRequest)| async move {
                format!("{} {}", method, req.path())
            },
        ))
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/tuple").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"GET /tuple");
}

#[actix_web::test]
async fn handler_can_return_response_builder_output() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
}

#[actix_web::test]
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

    let app = init_app!(router);

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/many").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"12");
}
