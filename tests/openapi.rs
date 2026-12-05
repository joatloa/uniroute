use http::{Method, StatusCode};
use uniroute::{
    Endpoint, OpenApiError, OpenApiMetadata, ParameterIn, Response as ApiResponse, Router,
};
use utoipa::openapi::path::ParameterBuilder;

// -------------------- Helpers --------------------

/// Creates a GET endpoint with the supplied OpenAPI metadata.
fn endpoint(path: &str, metadata: OpenApiMetadata) -> Endpoint {
    Endpoint::path(path)
        .method(Method::GET)
        .handler(|| async { "ok" })
        .open_api(metadata)
}

// -------------------- Document Generation --------------------

#[test]
fn generates_document_with_info_and_path_operation() {
    // ---- Setup
    let router = Router::new()
        .endpoint(endpoint(
            "/health",
            OpenApiMetadata {
                operation_id: Some("health".into()),
                summary: Some("Health check".into()),
                ..Default::default()
            },
        ))
        .unwrap();

    // ---- Generate and serialize the OpenAPI document.
    let document = router.openapi("Example", "1.0.0").unwrap();
    let value = serde_json::to_value(document).unwrap();

    // ---- Verify
    assert_eq!(value["info"]["title"], "Example");
    assert_eq!(value["info"]["version"], "1.0.0");
    assert_eq!(value["paths"]["/health"]["get"]["operationId"], "health");
    assert_eq!(
        value["paths"]["/health"]["get"]["responses"]["200"]["description"],
        "Success"
    );
}

// -------------------- Operation Validation --------------------

#[test]
fn rejects_duplicate_operation_ids() {
    // ---- Setup
    let router = Router::new()
        .endpoint(endpoint(
            "/one",
            OpenApiMetadata {
                operation_id: Some("duplicate".into()),
                ..Default::default()
            },
        ))
        .unwrap()
        .endpoint(endpoint(
            "/two",
            OpenApiMetadata {
                operation_id: Some("duplicate".into()),
                ..Default::default()
            },
        ))
        .unwrap();

    // ---- Attempt to generate the OpenAPI document.
    let result = router.openapi("Example", "1");

    // ---- Verify
    assert!(matches!(result, Err(OpenApiError::DuplicateOperationId(_))));
}

// -------------------- Path Parameter Validation --------------------

#[test]
fn rejects_undocumented_path_parameters() {
    // ---- Setup
    let router = Router::new()
        .endpoint(endpoint("/users/{id}", OpenApiMetadata::default()))
        .unwrap();

    // ---- Attempt to generate the OpenAPI document.
    let result = router.openapi("Example", "1");

    // ---- Verify
    assert!(matches!(
        result,
        Err(OpenApiError::MissingPathParameter { .. })
    ));
}

#[test]
fn accepts_documented_path_parameters() {
    // ---- Setup
    let parameter = ParameterBuilder::new()
        .name("id")
        .parameter_in(ParameterIn::Path)
        .required(utoipa::openapi::Required::True)
        .build();

    // Register a route with the documented path parameter.
    let router = Router::new()
        .endpoint(endpoint(
            "/users/{id}",
            OpenApiMetadata {
                parameters: vec![parameter],
                ..Default::default()
            },
        ))
        .unwrap();

    // ---- Generate the OpenAPI document.
    let result = router.openapi("Example", "1");

    // ---- Verify
    assert!(result.is_ok());
}

// -------------------- Response Validation --------------------

#[test]
fn rejects_duplicate_response_statuses() {
    // ---- Setup
    let router = Router::new()
        .endpoint(endpoint(
            "/",
            OpenApiMetadata {
                responses: vec![
                    ApiResponse {
                        status: StatusCode::OK,
                        description: "one".into(),
                        ..Default::default()
                    },
                    ApiResponse {
                        status: StatusCode::OK,
                        description: "two".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ))
        .unwrap();

    // ---- Attempt to generate the OpenAPI document.
    let result = router.openapi("Example", "1");

    // ---- Verify
    assert!(matches!(
        result,
        Err(OpenApiError::DuplicateResponseStatus { .. })
    ));
}

// -------------------- Parameter Validation --------------------

#[test]
fn rejects_duplicate_parameters_in_same_location() {
    // ---- Setup
    let first = utoipa::openapi::path::ParameterBuilder::new()
        .name("q")
        .parameter_in(ParameterIn::Query)
        .required(utoipa::openapi::Required::False)
        .build();

    let second = utoipa::openapi::path::ParameterBuilder::new()
        .name("q")
        .parameter_in(ParameterIn::Query)
        .required(utoipa::openapi::Required::False)
        .build();

    // Register an endpoint containing both parameters.
    let router = Router::new()
        .endpoint(endpoint(
            "/search",
            OpenApiMetadata {
                parameters: vec![first, second],
                ..Default::default()
            },
        ))
        .unwrap();

    // ---- Attempt to generate the OpenAPI document.
    let result = router.openapi("Example", "1");

    // ---- Verify
    assert!(matches!(
        result,
        Err(OpenApiError::DuplicateParameter { .. })
    ));
}
