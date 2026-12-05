use uniroute::{Endpoint, Method, Router};

use crate::{handlers, middleware, models::Todo};

pub struct AppConfig {
    pub app_name: String,
    pub version: String,
}

pub struct TodoStore {
    pub todos: Vec<Todo>,
}

pub fn create_router() -> Router {
    Router::new()
        .app_data(AppConfig {
            app_name: "Uniroute Todo API".to_string(),
            version: "0.1.0".to_string(),
        })
        .app_data(TodoStore {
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
