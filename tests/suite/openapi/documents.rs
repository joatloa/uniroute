use uniroute::{
    Components, OpenApiConfig, OpenApiDocument, OpenApiError, OpenApiMetadata, Router, Schema,
};
use utoipa::openapi::{ComponentsBuilder, ObjectBuilder, schema::Type};

use super::{endpoint, generate, utoipa_operations::todo_endpoint};

// -------------------- Helpers --------------------

/// Creates an imported document containing `GET /health`.
fn imported_document() -> OpenApiDocument {
    Router::new()
        .endpoint(endpoint("/health", OpenApiMetadata::default()))
        .unwrap()
        .openapi("Imported", "9")
        .unwrap()
}

/// Creates components containing a `Todo` schema of the supplied type.
pub fn todo_components(schema_type: Type) -> Components {
    ComponentsBuilder::new()
        .schema(
            "Todo",
            Schema::Object(ObjectBuilder::new().schema_type(schema_type).build()),
        )
        .build()
}

// -------------------- Imported Documents --------------------

#[test]
fn merges_operations_into_imported_document() {
    // ----- Setup
    let router = Router::new()
        .openapi_document(imported_document())
        .endpoint(todo_endpoint())
        .unwrap();

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert_eq!(value["info"]["title"], "Imported");
    assert!(value["paths"]["/health"]["get"].is_object());
    assert!(value["paths"]["/todos/{id}"]["get"].is_object());
}

#[test]
fn rejects_operation_already_in_imported_document() {
    // ----- Setup
    let router = Router::new()
        .openapi_document(imported_document())
        .endpoint(endpoint("/health", OpenApiMetadata::default()))
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(OpenApiError::DuplicateOperation { path, method })
            if path == "/health" && method == "get"
    ));
}

#[test]
fn accepts_identical_components() {
    // ----- Setup
    let mut document = imported_document();
    document.components = Some(todo_components(Type::String));

    let router = Router::new()
        .openapi_document(document)
        .openapi_config(OpenApiConfig {
            components: Some(todo_components(Type::String)),
            ..Default::default()
        });

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert_eq!(value["components"]["schemas"]["Todo"]["type"], "string");
}

#[test]
fn rejects_operation_id_used_by_imported_document() {
    // ----- Setup
    let metadata = || OpenApiMetadata {
        operation_id: Some("taken".into()),
        ..Default::default()
    };
    let document = Router::new()
        .endpoint(endpoint("/imported", metadata()))
        .unwrap()
        .openapi("Imported", "1")
        .unwrap();
    let router = Router::new()
        .openapi_document(document)
        .endpoint(endpoint("/own", metadata()))
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(result, Err(OpenApiError::DuplicateOperationId(id)) if id == "taken"));
}

// -------------------- Nested Routers --------------------

#[test]
fn nested_operations_use_prefix() {
    // ----- Setup
    let nested = Router::new()
        .endpoint(endpoint("/", OpenApiMetadata::default()))
        .unwrap()
        .endpoint(todo_endpoint())
        .unwrap();
    let router = Router::new().nest("/api", nested).unwrap();

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    let paths = value["paths"].as_object().unwrap();

    assert_eq!(paths.len(), 2);
    assert!(paths["/api"]["get"].is_object());
    assert!(paths["/api/todos/{id}"]["get"].is_object());
}
