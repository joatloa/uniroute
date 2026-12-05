mod common;

use actix_web::{http::StatusCode, test};
use http::Method;
use uniroute::{Endpoint, Router};

// -------------------- Routing --------------------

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

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/hello").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.as_ref(), b"hello");
}

#[actix_web::test]
async fn unmatched_path_returns_404() {
    // ----- Setup
    let app = init_app!(Router::new());

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/missing").to_request()).await;

    // ----- Verify Response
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

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::post().uri("/resource").to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET");
}

#[test]
async fn rejects_endpoint_without_methods() {
    // ----- Setup
    let result = Router::new().endpoint(Endpoint::path("/empty").handler(|| async { "x" }));

    // ----- Verify Result
    assert!(result.is_err());
}

#[test]
async fn rejects_duplicate_method_in_endpoint() {
    // ----- Setup
    let endpoint = Endpoint::path("/same")
        .methods([Method::GET, Method::GET])
        .handler(|| async { "x" });

    // ----- Verify Result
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

    // ----- Verify Result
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

    // ----- Verify Result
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

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/items/42").to_request()).await;

    // ----- Verify Response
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

    // ----- Verify Result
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

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::put().uri("/multi").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET, POST");
}

// -------------------- Built-in OpenAPI Routes --------------------

#[actix_web::test]
async fn scalar_reference_route_is_served_by_default() {
    // ----- Setup
    let app = init_app!(Router::new());

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get().uri("/api/reference").to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );

    let body = test::read_body(response).await;
    let html = std::str::from_utf8(&body).unwrap();

    assert!(html.contains("@scalar/api-reference"));
    assert!(html.contains("/api/openapi.json"));
}

#[actix_web::test]
async fn openapi_json_route_returns_generated_document() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(|| async { "ok" })
                .open_api(uniroute::OpenApiMetadata {
                    operation_id: Some("health".into()),
                    summary: Some("Health check".into()),
                    ..Default::default()
                }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/api/openapi.json")
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);

    let body = test::read_body(response).await;
    let document: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(document["info"]["title"], "Uniroute API");
    assert_eq!(document["paths"]["/health"]["get"]["operationId"], "health");
}

#[actix_web::test]
async fn openapi_routes_can_be_disabled() {
    // ----- Setup
    let router = Router::new().openapi_config(uniroute::OpenApiConfig::default().disabled());
    let app = init_app!(router);

    // ----- Execute request
    let reference = test::call_service(
        &app,
        test::TestRequest::get().uri("/api/reference").to_request(),
    )
    .await;

    let document = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/api/openapi.json")
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(reference.status(), StatusCode::NOT_FOUND);
    assert_eq!(document.status(), StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn openapi_routes_use_configured_paths_and_document_info() {
    // ----- Setup
    let config = uniroute::OpenApiConfig::new("Custom API", "2.0")
        .reference_path("/docs")
        .json_path("/schema.json");

    let app = init_app!(Router::new().openapi_config(config));

    // ----- Execute request
    let reference =
        test::call_service(&app, test::TestRequest::get().uri("/docs").to_request()).await;

    let document = test::call_service(
        &app,
        test::TestRequest::get().uri("/schema.json").to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(reference.status(), StatusCode::OK);

    let body = test::read_body(document).await;
    let value: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(value["info"]["title"], "Custom API");
    assert_eq!(value["info"]["version"], "2.0");
}
