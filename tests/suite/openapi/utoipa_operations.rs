use http::Method;
use uniroute::{Endpoint, OpenApiConfig, OpenApiError, OpenApiMetadata, RouteError, Router};
use utoipa::{ToSchema, openapi::schema::Type};

use super::{documents::todo_components, endpoint, generate};

// -------------------- Types --------------------

#[derive(ToSchema)]
#[allow(dead_code)]
struct Todo {
    id: u32,
}

struct GetTodo;

#[utoipa::path(
    get,
    path = "/todos/{id}",
    operation_id = "getTodo",
    params(("id" = u32, Path)),
    responses((status = 200, description = "Todo found", body = Todo)),
    impl_for = GetTodo
)]
async fn get_todo() -> &'static str {
    "todo"
}

// -------------------- Helpers --------------------

/// Creates the endpoint documented by the Utoipa macro.
pub fn todo_endpoint() -> Endpoint {
    Endpoint::handler_with_utoipa::<GetTodo, _, _, _>(get_todo)
}

// -------------------- Utoipa Operations --------------------

#[test]
fn documents_utoipa_operation_with_prefix_and_schemas() {
    // ----- Setup
    let router = Router::new()
        .endpoint(todo_endpoint().path_prefix("/api").path_suffix(".json"))
        .unwrap();

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert_eq!(
        value["paths"]["/api/todos/{id}.json"]["get"]["operationId"],
        "getTodo"
    );
    assert!(value["paths"].get("/todos/{id}").is_none());
    assert!(value["components"]["schemas"]["Todo"].is_object());
}

#[test]
fn rejects_methods_that_differ_from_utoipa_operation() {
    // ----- Register endpoint
    let result = Router::new().endpoint(todo_endpoint().method(Method::POST));

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(RouteError::UtoipaMethodMismatch { path }) if path == "/todos/{id}"
    ));
}

#[test]
fn rejects_operation_id_shared_by_manual_and_utoipa_operations() {
    // ----- Setup
    let metadata = OpenApiMetadata {
        operation_id: Some("getTodo".into()),
        ..Default::default()
    };
    let router = Router::new()
        .endpoint(endpoint("/other", metadata))
        .unwrap()
        .endpoint(todo_endpoint())
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(result, Err(OpenApiError::DuplicateOperationId(id)) if id == "getTodo"));
}

#[test]
fn rejects_conflicting_components() {
    // ----- Setup
    let router = Router::new()
        .openapi_config(OpenApiConfig {
            components: Some(todo_components(Type::String)),
            ..Default::default()
        })
        .endpoint(todo_endpoint())
        .unwrap();

    // ----- Generate OpenAPI document
    let result = router.openapi("Example", "1");

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(OpenApiError::DuplicateComponent { category, name })
            if category == "schemas" && name == "Todo"
    ));
}
