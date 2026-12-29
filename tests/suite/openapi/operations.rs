use http::{Method, StatusCode};
use serde_json::json;
use uniroute::{
    Content, ExternalDocs, OpenApiError, OpenApiMetadata, ParameterIn, RequestBody,
    Response as ApiResponse, Router, Schema, SecurityRequirement, Server,
};
use utoipa::openapi::{ObjectBuilder, path::ParameterBuilder, schema::Type};

use super::{endpoint, generate};

// -------------------- Rendering --------------------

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

#[test]
fn renders_every_metadata_field() {
    // ----- Setup
    let content = |content_type: &str, schema| Content {
        content_type: content_type.into(),
        schema,
    };
    let text = || Schema::Object(ObjectBuilder::new().schema_type(Type::String).build());
    let metadata = OpenApiMetadata {
        description: Some("Creates a user.".into()),
        tags: vec!["users".into()],
        deprecated: true,
        request_body: Some(RequestBody {
            description: Some("The user.".into()),
            required: true,
            content: vec![content("application/json", Some(text()))],
        }),
        responses: vec![
            ApiResponse {
                status: StatusCode::CREATED,
                description: "Created".into(),
                content: vec![content("text/plain", None)],
            },
            ApiResponse {
                status: StatusCode::CONFLICT,
                description: "Taken".into(),
                content: Vec::new(),
            },
        ],
        security: Some(vec![SecurityRequirement::new("token", ["write"])]),
        servers: Some(vec![Server::new("https://users.example")]),
        external_docs: Some(
            ExternalDocs::builder()
                .url("https://docs.example")
                .description(Some("More"))
                .build(),
        ),
        ..Default::default()
    };
    let router = Router::new()
        .endpoint(endpoint("/users", metadata))
        .unwrap();

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert_eq!(
        value["paths"]["/users"]["get"],
        json!({
            "description": "Creates a user.",
            "tags": ["users"],
            "deprecated": true,
            "requestBody": {
                "description": "The user.",
                "required": true,
                "content": { "application/json": { "schema": { "type": "string" } } },
            },
            "responses": {
                "201": { "description": "Created", "content": { "text/plain": {} } },
                "409": { "description": "Taken" },
            },
            "security": [{ "token": ["write"] }],
            "servers": [{ "url": "https://users.example" }],
            "externalDocs": { "url": "https://docs.example", "description": "More" },
        })
    );
}

#[test]
fn skips_methods_unsupported_by_openapi() {
    // ----- Setup
    let router = Router::new()
        .endpoint(endpoint("/tunnel/{id}", OpenApiMetadata::default()).method(Method::CONNECT))
        .unwrap();

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert!(value["paths"].as_object().unwrap().is_empty());
}

// -------------------- Operation IDs --------------------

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

// -------------------- Parameters --------------------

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

#[test]
fn duplicate_parameters_name_their_location() {
    for (location, expected) in [
        (ParameterIn::Header, "header"),
        (ParameterIn::Cookie, "cookie"),
        (ParameterIn::Path, "path"),
    ] {
        // ----- Setup
        let parameter = || {
            ParameterBuilder::new()
                .name("p")
                .parameter_in(location.clone())
                .build()
        };
        let metadata = OpenApiMetadata {
            parameters: vec![parameter(), parameter()],
            ..Default::default()
        };
        let router = Router::new().endpoint(endpoint("/", metadata)).unwrap();

        // ----- Generate OpenAPI document
        let error = router.openapi("Example", "1").err().unwrap();

        // ----- Verify Error
        assert_eq!(
            error.to_string(),
            format!("duplicate parameter `p` in `{expected}` for path `/`")
        );
    }
}

#[test]
fn route_syntax_is_converted() {
    for (pattern, parameters, expected) in [
        ("/files/{*path}", &["path"][..], "/files/{path}"),
        ("/{a}/x{b}.json", &["a", "b"], "/{a}/x{b}.json"),
        ("/{{literal}}/{id}", &["id"], "/%7Bliteral%7D/{id}"),
    ] {
        // ----- Setup
        let parameters = parameters
            .iter()
            .map(|name| {
                ParameterBuilder::new()
                    .name(*name)
                    .parameter_in(ParameterIn::Path)
                    .build()
            })
            .collect();
        let metadata = OpenApiMetadata {
            parameters,
            ..Default::default()
        };
        let router = Router::new().endpoint(endpoint(pattern, metadata)).unwrap();

        // ----- Generate OpenAPI document
        let value = generate(&router);

        // ----- Verify Document
        let paths: Vec<_> = value["paths"].as_object().unwrap().keys().collect();
        assert_eq!(paths, [expected]);
    }
}

// -------------------- Responses --------------------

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
