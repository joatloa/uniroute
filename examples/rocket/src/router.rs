use uniroute::{Endpoint, Method, Router};

use crate::{
    handlers, middleware,
    models::{self, Todo},
};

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
        // Shared across all workers.
        .app_data(AppConfig {
            app_name: "Uniroute Todo API".to_string(),
            version: "0.1.0".to_string(),
        })
        .app_data(TodoStore {
            todos: vec![
                models::Todo {
                    id: 1,
                    title: "Learn Rust".to_string(),
                    completed: true,
                },
                models::Todo {
                    id: 2,
                    title: "Build an API".to_string(),
                    completed: false,
                },
                models::Todo {
                    id: 3,
                    title: "Explore Uniroute middleware".to_string(),
                    completed: false,
                },
            ],
        })
        // Router middleware wraps the entire dispatch pipeline.
        .middleware(middleware::logger)
        .middleware(middleware::response_header)
        .endpoints(vec![
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(handlers::health),
            Endpoint::path("/todos/{id}")
                .method(Method::GET)
                .middleware(middleware::api_key)
                .handler(handlers::get_todo),
            Endpoint::path("/todos")
                .method(Method::GET)
                .middleware(middleware::api_key)
                .handler(handlers::list_todos),
        ])
        .expect("Failed to register endpoints")
}
