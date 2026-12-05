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
    // ----- Setup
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

    // ----- Generate OpenAPI document
    let document = router.openapi("Example", "1.0.0").unwrap();
    let value = serde_json::to_value(document).unwrap();

    // ----- Verify Document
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
    // ----- Setup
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

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(result, Err(OpenApiError::DuplicateOperationId(_))));
}

// -------------------- Path Parameter Validation --------------------

#[test]
fn rejects_undocumented_path_parameters() {
    // ----- Setup
    let router = Router::new()
        .endpoint(endpoint("/users/{id}", OpenApiMetadata::default()))
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(OpenApiError::MissingPathParameter { .. })
    ));
}

#[test]
fn accepts_documented_path_parameters() {
    // ----- Setup
    let parameter = ParameterBuilder::new()
        .name("id")
        .parameter_in(ParameterIn::Path)
        .required(utoipa::openapi::Required::True)
        .build();

    let router = Router::new()
        .endpoint(endpoint(
            "/users/{id}",
            OpenApiMetadata {
                parameters: vec![parameter],
                ..Default::default()
            },
        ))
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Document
    assert!(result.is_ok());
}

// -------------------- Response Validation --------------------

#[test]
fn rejects_duplicate_response_statuses() {
    // ----- Setup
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

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(OpenApiError::DuplicateResponseStatus { .. })
    ));
}

// -------------------- Parameter Validation --------------------

#[test]
fn rejects_duplicate_parameters_in_same_location() {
    // ----- Setup
    let first = ParameterBuilder::new()
        .name("q")
        .parameter_in(ParameterIn::Query)
        .required(utoipa::openapi::Required::False)
        .build();

    let second = ParameterBuilder::new()
        .name("q")
        .parameter_in(ParameterIn::Query)
        .required(utoipa::openapi::Required::False)
        .build();

    let router = Router::new()
        .endpoint(endpoint(
            "/search",
            OpenApiMetadata {
                parameters: vec![first, second],
                ..Default::default()
            },
        ))
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(OpenApiError::DuplicateParameter { .. })
    ));
}

// -------------------- Distinct Parameter Locations --------------------

#[test]
fn accepts_same_parameter_name_in_different_locations() {
    // ----- Setup
    let query = ParameterBuilder::new()
        .name("token")
        .parameter_in(ParameterIn::Query)
        .required(utoipa::openapi::Required::False)
        .build();

    let header = ParameterBuilder::new()
        .name("token")
        .parameter_in(ParameterIn::Header)
        .required(utoipa::openapi::Required::False)
        .build();

    let router = Router::new()
        .endpoint(endpoint(
            "/resource",
            OpenApiMetadata {
                parameters: vec![query, header],
                ..Default::default()
            },
        ))
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Document
    assert!(result.is_ok());
}
