use uniroute::{Endpoint, HttpResponse, Method, Router, StatusCode, test};

use crate::support::{answer, named, text};

// -------------------- Methods --------------------

#[tokio::test]
async fn put_patch_delete_and_custom_methods() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::PUT)
                .handler(|| async { "put" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::PATCH)
                .handler(|| async { "patch" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::DELETE)
                .handler(|| async { "delete" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::OPTIONS)
                .handler(|| async { "options" }),
        )
        .unwrap();

    for (request, expected) in [
        (test::TestRequest::put(), "put"),
        (test::TestRequest::patch(), "patch"),
        (test::TestRequest::delete(), "delete"),
        (test::TestRequest::get().method(Method::OPTIONS), "options"),
    ] {
        let response = test::call_service(&router, request.uri("/r"))
            .await
            .unwrap();
        assert_eq!(text(response).await, expected);
    }
}

// -------------------- Method Not Allowed --------------------

#[tokio::test]
async fn matched_path_with_wrong_method_returns_405_and_allow() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/resource")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::post().uri("/resource"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET, HEAD");
}

#[tokio::test]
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

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::put().uri("/multi"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET, HEAD, POST");
}

// -------------------- HEAD --------------------

#[tokio::test]
async fn head_is_answered_by_get_without_the_body() {
    let router = Router::new()
        .endpoint(named(Method::GET, "/page"))
        .unwrap()
        .endpoint(named(Method::POST, "/form"))
        .unwrap();
    let head = |path: &'static str| {
        let request = test::TestRequest::default().method(Method::HEAD).uri(path);
        test::call_service(&router, request)
    };

    let response = head("/page").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-length"], "9");
    assert!(test::read_body(response).await.unwrap().is_empty());

    let response = head("/form").await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

    let response = head("/api/openapi.json").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(test::read_body(response).await.unwrap().is_empty());
}

#[tokio::test]
async fn explicit_head_endpoint_is_preferred() {
    let router = Router::new()
        .endpoint(named(Method::GET, "/page"))
        .unwrap()
        .endpoint(
            Endpoint::path("/page")
                .method(Method::HEAD)
                .handler(|| async { HttpResponse::Accepted().finish() }),
        )
        .unwrap();

    assert_eq!(answer(&router, Method::HEAD, "/page").await, "202");
}

#[tokio::test]
async fn head_does_not_add_a_length_to_bodyless_statuses() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { HttpResponse::NoContent().finish() }),
        )
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::default().method(Method::HEAD);
    let response = test::call_service(&router, request).await.unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!response.headers().contains_key("content-length"));
}
