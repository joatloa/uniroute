use uniroute::{Endpoint, Method, OpenApi, Router};

use crate::{handlers, middleware, models::Todo, openapi::ApiDoc};

// -------------------- Application Data --------------------

pub struct AppConfig {
    pub app_name: String,
    pub version: String,
}

pub struct TodoStore {
    pub todos: Vec<Todo>,
}

// -------------------- Router --------------------

pub fn create_router() -> Router {
    Router::new()
        // ----- OpenAPI Configuration
        .openapi_document(ApiDoc::openapi())
        // ----- Application Data
        // Shared across all workers.
        .app_data(AppConfig {
            app_name: "Uniroute Todo API".to_string(),
            version: "0.1.0".to_string(),
        })
        // A separate TodoStore instance is created for each worker.
        .app_data_factory(|| TodoStore {
            todos: vec![
                Todo {
                    id: 1,
                    title: "Learn Rust".to_string(),
                    completed: true,
                },
                Todo {
                    id: 2,
                    title: "Build an API".to_string(),
                    completed: false,
                },
                Todo {
                    id: 3,
                    title: "Explore Uniroute middleware".to_string(),
                    completed: false,
                },
            ],
        })
        .unwrap()
        // ----- Router Middleware
        .middleware(middleware::logger)
        .middleware(middleware::response_header)
        // ----- Endpoints
        .endpoints(vec![
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(handlers::health)
                .utoipa_path::<handlers::HealthPath>(),
            Endpoint::path("/todos")
                .method(Method::GET)
                .middleware(middleware::api_key)
                .handler(handlers::list_todos)
                .utoipa_path::<handlers::ListTodosPath>(),
            Endpoint::path("/todos/{id}")
                .method(Method::GET)
                .middleware(middleware::api_key)
                .handler(handlers::get_todo)
                .utoipa_path::<handlers::GetTodoPath>(),
        ])
        .expect("Failed to register endpoints")
}
