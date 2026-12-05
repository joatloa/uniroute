mod common;

use actix_web::{http::StatusCode, test};
use http::Method;
use uniroute::{Endpoint, Router};

#[actix_web::test]
async fn dispatches_matching_route() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/hello")
                .method(Method::GET)
                .handler(|| async { "hello" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Call
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/hello").to_request()).await;

    // ----- Verify
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.as_ref(), b"hello");
}

#[actix_web::test]
async fn unmatched_path_returns_404() {
    // ----- Setup
    let app = init_app!(Router::new());

    // ----- Call
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/missing").to_request()).await;

    // ----- Verify
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn matched_path_with_wrong_method_returns_405_and_allow() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/resource")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Call
    let response = test::call_service(
        &app,
        test::TestRequest::post().uri("/resource").to_request(),
    )
    .await;

    // ----- Verify
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET");
}

#[test]
async fn rejects_endpoint_without_methods() {
    // ----- Setup
    let result = Router::new().endpoint(Endpoint::path("/empty").handler(|| async { "x" }));

    // ----- Verify
    assert!(result.is_err());
}

#[test]
async fn rejects_duplicate_method_in_endpoint() {
    // ----- Setup
    let endpoint = Endpoint::path("/same")
        .methods([Method::GET, Method::GET])
        .handler(|| async { "x" });

    // ----- Verify
    assert!(Router::new().endpoint(endpoint).is_err());
}

#[test]
async fn rejects_duplicate_registration_for_same_path_and_method() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/same")
                .method(Method::GET)
                .handler(|| async { "one" }),
        )
        .unwrap();

    let result = router.endpoint(
        Endpoint::path("/same")
            .method(Method::GET)
            .handler(|| async { "two" }),
    );

    // ----- Verify
    assert!(result.is_err());
}

#[test]
async fn permits_different_methods_for_same_path() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/same")
                .method(Method::GET)
                .handler(|| async { "get" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/same")
                .method(Method::POST)
                .handler(|| async { "post" }),
        );

    // ----- Verify
    assert!(router.is_ok());
}

#[actix_web::test]
async fn route_parameters_match_encoded_segments() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/items/{id}").method(Method::GET).handler(
            |request: uniroute::HttpRequest| async move { request.param("id").unwrap_or_default() },
        ))
        .unwrap();
    let app = init_app!(router);

    // ----- Call
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/items/42").to_request()).await;

    // ----- Verify
    assert_eq!(test::read_body(response).await.as_ref(), b"42");
}

#[test]
async fn rejects_invalid_route_patterns() {
    // ----- Setup
    let result = Router::new().endpoint(
        Endpoint::path("/users/{id")
            .method(Method::GET)
            .handler(|| async { "x" }),
    );

    // ----- Verify
    assert!(result.is_err());
}

#[actix_web::test]
async fn allow_header_contains_all_registered_methods() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/multi")
                .method(Method::POST)
                .handler(|| async { "post" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/multi")
                .method(Method::GET)
                .handler(|| async { "get" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Call
    let response =
        test::call_service(&app, test::TestRequest::put().uri("/multi").to_request()).await;

    // ----- Verify
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET, POST");
}
