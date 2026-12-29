use uniroute::{
    Endpoint, HttpResponse, Method, OpenApiConfig, OpenApiError, OpenApiMetadata, Router,
    StatusCode, UnirouteError, test,
};

use super::endpoint;
use crate::support::{answer, named};

// -------------------- Default Routes --------------------

#[tokio::test]
async fn scalar_reference_route_is_served_by_default() {
    // ----- Setup
    let router = Router::new();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/api/reference"))
        .await
        .unwrap();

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

    let body = test::read_body(response).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();

    assert!(html.contains("@scalar/api-reference"));
    assert!(html.contains("/api/openapi.json"));
}

#[tokio::test]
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

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/api/openapi.json"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);

    let document = test::read_body_json(response).await.unwrap();

    assert_eq!(document["info"]["title"], "Uniroute API");
    assert_eq!(document["paths"]["/health"]["get"]["operationId"], "health");
}

#[tokio::test]
async fn nested_endpoints_are_documented_below_the_prefix() {
    let users = Router::new()
        .endpoint(named(Method::GET, "/list").open_api(OpenApiMetadata::default()))
        .unwrap();
    let mut router = Router::new();
    let paths = |router: Router| async move {
        let request = test::TestRequest::get().uri("/api/openapi.json");
        let document = test::call_and_read_body_json(&router, request)
            .await
            .unwrap();
        document["paths"].as_object().unwrap().len()
    };
    assert_eq!(paths(router.clone()).await, 0);

    // The cached document is replaced after a change.
    router = router.nest("/users", users).unwrap();
    assert_eq!(paths(router.clone()).await, 1);
    router
        .add_endpoint(named(Method::GET, "/health").open_api(OpenApiMetadata::default()))
        .unwrap();
    assert_eq!(paths(router.clone()).await, 2);

    let document = router.openapi("API", "1").unwrap();
    assert!(document.paths.paths.contains_key("/users/list"));
}

#[tokio::test]
async fn reference_script_is_pinned_and_replaceable() {
    let page = |router: Router| async move {
        let request = test::TestRequest::get().uri("/api/reference");
        let body = test::call_and_read_body(&router, request).await.unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    };

    let html = page(Router::new()).await;
    assert!(html.contains("@scalar/api-reference@"));
    assert!(html.contains(r#"integrity="sha384-"#));

    let html = page(Router::new().openapi_script("/assets/scalar.js?a=\"&b", None)).await;
    assert!(html.contains(r#"<script src="/assets/scalar.js?a=&quot;&amp;b"></script>"#));
    assert!(!html.contains("integrity"));
}

// -------------------- Configured Routes --------------------

#[tokio::test]
async fn openapi_routes_can_be_disabled() {
    // ----- Setup
    let router = Router::new().openapi_config(uniroute::OpenApiConfig::default().disabled());

    // ----- Execute request
    let reference = test::call_service(&router, test::TestRequest::get().uri("/api/reference"))
        .await
        .unwrap();

    let document = test::call_service(&router, test::TestRequest::get().uri("/api/openapi.json"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(reference.status(), StatusCode::NOT_FOUND);
    assert_eq!(document.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn openapi_routes_use_configured_paths_and_document_info() {
    // ----- Setup
    let config = uniroute::OpenApiConfig::new("Custom API", "2.0")
        .reference_path("/docs")
        .json_path("/schema.json");

    let router = Router::new().openapi_config(config);

    // ----- Execute request
    let reference = test::call_service(&router, test::TestRequest::get().uri("/docs"))
        .await
        .unwrap();

    let document =
        test::call_and_read_body_json(&router, test::TestRequest::get().uri("/schema.json"))
            .await
            .unwrap();

    // ----- Verify Response
    assert_eq!(reference.status(), StatusCode::OK);

    assert_eq!(document["info"]["title"], "Custom API");
    assert_eq!(document["info"]["version"], "2.0");
}

#[tokio::test]
async fn routes_can_be_disabled_separately() {
    for (config, reference, json) in [
        (OpenApiConfig::default().without_reference(), 404, 200),
        // The reference page needs the document.
        (OpenApiConfig::default().without_json(), 404, 404),
        (
            OpenApiConfig {
                json_path: None,
                ..Default::default()
            },
            404,
            404,
        ),
    ] {
        // ----- Setup
        let router = Router::new().openapi_config(config);

        for (path, expected) in [("/api/reference", reference), ("/api/openapi.json", json)] {
            // ----- Execute Request
            let request = test::TestRequest::get().uri(path);
            let response = test::call_service(&router, request).await.unwrap();

            // ----- Verify Response
            assert_eq!(response.status().as_u16(), expected, "{path}");
        }
    }
}

// -------------------- Dispatch --------------------

#[tokio::test]
async fn other_methods_are_not_allowed() {
    // ----- Setup
    let router = Router::new()
        .endpoint(named(Method::POST, "/api/reference"))
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::post().uri("/api/reference");
    let response = test::call_service(&router, request).await.unwrap();

    // ----- Verify Response
    // The built-in routes come before the registered ones.
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers()["allow"], "GET, HEAD");
}

#[tokio::test]
async fn invalid_documents_are_pipeline_errors() {
    // ----- Setup
    let router = Router::new()
        .endpoint(endpoint("/users/{id}", OpenApiMetadata::default()))
        .unwrap();

    for path in ["/api/openapi.json", "/api/reference"] {
        // ----- Execute Request
        let request = test::TestRequest::get().uri(path);
        let error: UnirouteError = test::call_service(&router, request).await.err().unwrap();

        // ----- Verify Error
        assert!(matches!(
            error.downcast_ref::<OpenApiError>(),
            Some(OpenApiError::MissingPathParameter { .. })
        ));
    }

    // ----- Verify Error Handler
    let router = router.on_error(|_, _| async { HttpResponse::BadGateway().finish() });
    assert_eq!(
        answer(&router, Method::GET, "/api/openapi.json").await,
        "502"
    );
}
