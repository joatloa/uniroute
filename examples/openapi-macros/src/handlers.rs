use serde::Deserialize;

use uniroute::{
    extract::{Path, Query, WorkerData},
    HttpResponse,
};

use crate::{
    models::{ErrorResponse, HealthResponse, Todo},
    router::{AppConfig, TodoStore},
};

// -------------------- Utoipa Path Types --------------------

pub struct HealthPath;
pub struct ListTodosPath;
pub struct GetTodoPath;

// -------------------- Health --------------------

#[utoipa::path(
    get,
    path = "/health",
    impl_for = HealthPath,
    operation_id = "health_check",
    tag = "Health",
    summary = "Check API health",
    description = "Returns the application name, version, and health status.",
    responses(
        (
            status = 200,
            description = "Application is healthy",
            body = HealthResponse
        )
    )
)]
pub async fn health(config: WorkerData<AppConfig>) -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "status": "ok",
            "app": config.app_name,
            "version": config.version,
        }))
        .unwrap()
}

// -------------------- Get Todo --------------------

#[derive(Deserialize)]
pub struct TodoPath {
    pub id: u32,
}

#[utoipa::path(
    get,
    path = "/todos/{id}",
    impl_for = GetTodoPath,
    operation_id = "get_todo",
    tag = "Todos",
    summary = "Get a todo",
    description = "Retrieves a todo by its ID.",
    params(
        (
            "id" = u32,
            Path,
            description = "The ID of the todo to retrieve."
        ),
        (
            "x-api-key" = String,
            Header,
            description = "API key required to access Todo endpoints."
        )
    ),
    responses(
        (
            status = 200,
            description = "Todo retrieved successfully",
            body = Todo
        ),
        (
            status = 404,
            description = "Todo not found",
            body = ErrorResponse
        ),
        (
            status = 401,
            description = "Missing or invalid API key",
            body = ErrorResponse
        )
    )
)]
pub async fn get_todo(Path(path): Path<TodoPath>, store: WorkerData<TodoStore>) -> HttpResponse {
    match store.todos.iter().find(|todo| todo.id == path.id) {
        Some(todo) => HttpResponse::Ok()
            .json(&serde_json::json!({
                "id": todo.id,
                "title": todo.title,
                "completed": todo.completed,
            }))
            .unwrap(),

        None => HttpResponse::NotFound()
            .json(&serde_json::json!({
                "error": "Todo not found",
            }))
            .unwrap(),
    }
}

// -------------------- List Todos --------------------

#[derive(Deserialize)]
pub struct TodoQuery {
    pub completed: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/todos",
    impl_for = ListTodosPath,
    operation_id = "list_todos",
    tag = "Todos",
    summary = "List todos",
    description = "Returns all todos, optionally filtered by completion status.",
    params(
        (
            "completed" = Option<bool>,
            Query,
            description = "Filter todos by completion status."
        ),
        (
            "x-api-key" = String,
            Header,
            description = "API key required to access Todo endpoints."
        )
    ),
    responses(
        (
            status = 200,
            description = "Todos retrieved successfully",
            body = [Todo]
        ),
        (
            status = 401,
            description = "Missing or invalid API key",
            body = ErrorResponse
        )
    )
)]
pub async fn list_todos(
    Query(query): Query<TodoQuery>,
    store: WorkerData<TodoStore>,
) -> HttpResponse {
    let todos: Vec<_> = store
        .todos
        .iter()
        .filter(|todo| {
            query
                .completed
                .is_none_or(|completed| todo.completed == completed)
        })
        .map(|todo| {
            serde_json::json!({
                "id": todo.id,
                "title": todo.title,
                "completed": todo.completed,
            })
        })
        .collect();

    HttpResponse::Ok().json(&todos).unwrap()
}
