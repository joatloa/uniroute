use serde::Deserialize;

use uniroute::{
    extract::{Path, Query, WorkerData},
    HttpResponse,
};

use crate::router::{AppConfig, TodoStore};

// -------- Health

pub async fn health(config: WorkerData<AppConfig>) -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "status": "ok",
            "app": config.app_name,
            "version": config.version,
        }))
        .unwrap()
}

// -------- Get Todo

#[derive(Deserialize)]
pub struct TodoPath {
    pub id: u32,
}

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

// -------- List Todos

#[derive(Deserialize)]
pub struct TodoQuery {
    pub completed: Option<bool>,
}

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
