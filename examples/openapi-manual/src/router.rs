use uniroute::{
    utoipa_openapi::{
        path::ParameterBuilder,
        schema::{Array, ObjectBuilder, Type},
    },
    Content, Endpoint, Method, OpenApiConfig, OpenApiMetadata, ParameterIn, Required, Response,
    Router, Schema, StatusCode,
};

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

// -------------------- Helpers --------------------

fn parameter(
    name: &str,
    location: ParameterIn,
    required: Required,
    description: &str,
    schema: Schema,
) -> uniroute::OpenApiParameter {
    ParameterBuilder::new()
        .name(name)
        .parameter_in(location)
        .required(required)
        .description(Some(description))
        .schema(Some(schema))
        .build()
}

// -------------------- OpenAPI Responses --------------------

fn json_response(status: StatusCode, description: &str, schema: Schema) -> Response {
    Response {
        status,
        description: description.to_string(),
        content: vec![Content {
            content_type: "application/json".to_string(),
            schema: Some(schema),
        }],
    }
}

// -------------------- Router --------------------

pub fn create_router() -> Router {
    Router::new()
        // ----- OpenAPI Configuration
        .openapi_config(OpenApiConfig::new("Uniroute Todo API", "0.1.0"))
        // ----- Application Data
        // Shared across all workers.
        .app_data(AppConfig {
            app_name: "Uniroute Todo API".to_string(),
            version: "0.1.0".to_string(),
        })
        // A separate TodoStore instance is created for each worker.
        .app_data_factory(|| TodoStore {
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
        .unwrap()
        // ----- Router Middleware
        .middleware(middleware::logger)
        .middleware(middleware::response_header)
        // ----- Endpoints
        .endpoints(vec![
            Endpoint::path("/health")
                .method(Method::GET)
                .open_api(OpenApiMetadata {
                    operation_id: Some("health_check".into()),
                    summary: Some("Check API health".into()),
                    description: Some(
                        "Returns the application name, version, and health status.".into(),
                    ),
                    tags: vec!["Health".into()],
                    responses: vec![json_response(
                        StatusCode::OK,
                        "Application is healthy",
                        Schema::Object(
                            ObjectBuilder::new()
                                .property("status", ObjectBuilder::new().schema_type(Type::String))
                                .required("status")
                                .property("app", ObjectBuilder::new().schema_type(Type::String))
                                .required("app")
                                .property("version", ObjectBuilder::new().schema_type(Type::String))
                                .required("version")
                                .build(),
                        ),
                    )],
                    ..Default::default()
                })
                .handler(handlers::health),
            Endpoint::path("/todos")
                .method(Method::GET)
                .middleware(middleware::api_key)
                .open_api(OpenApiMetadata {
                    operation_id: Some("list_todos".into()),
                    summary: Some("List todos".into()),
                    description: Some(
                        "Returns all todos, optionally filtered by completion status.".into(),
                    ),
                    tags: vec!["Todos".into()],
                    parameters: vec![
                        parameter(
                            "completed",
                            ParameterIn::Query,
                            Required::False,
                            "Filter todos by completion status.",
                            Schema::Object(ObjectBuilder::new().schema_type(Type::Boolean).build()),
                        ),
                        parameter(
                            "x-api-key",
                            ParameterIn::Header,
                            Required::True,
                            "API key required to access Todo endpoints.",
                            Schema::Object(ObjectBuilder::new().schema_type(Type::String).build()),
                        ),
                    ],
                    responses: vec![
                        json_response(
                            StatusCode::OK,
                            "Todos retrieved successfully",
                            Schema::Array(Array::new(Schema::Object(
                                ObjectBuilder::new()
                                    .property("id", ObjectBuilder::new().schema_type(Type::Integer))
                                    .required("id")
                                    .property(
                                        "title",
                                        ObjectBuilder::new().schema_type(Type::String),
                                    )
                                    .required("title")
                                    .property(
                                        "completed",
                                        ObjectBuilder::new().schema_type(Type::Boolean),
                                    )
                                    .required("completed")
                                    .build(),
                            ))),
                        ),
                        json_response(
                            StatusCode::UNAUTHORIZED,
                            "Missing or invalid API key",
                            Schema::Object(
                                ObjectBuilder::new()
                                    .property(
                                        "error",
                                        ObjectBuilder::new().schema_type(Type::String),
                                    )
                                    .required("error")
                                    .build(),
                            ),
                        ),
                    ],
                    ..Default::default()
                })
                .handler(handlers::list_todos),
            Endpoint::path("/todos/{id}")
                .method(Method::GET)
                .middleware(middleware::api_key)
                .open_api(OpenApiMetadata {
                    operation_id: Some("get_todo".into()),
                    summary: Some("Get a todo".into()),
                    description: Some("Retrieves a todo by its ID.".into()),
                    tags: vec!["Todos".into()],
                    parameters: vec![
                        parameter(
                            "id",
                            ParameterIn::Path,
                            Required::True,
                            "The ID of the todo to retrieve.",
                            Schema::Object(ObjectBuilder::new().schema_type(Type::Integer).build()),
                        ),
                        parameter(
                            "x-api-key",
                            ParameterIn::Header,
                            Required::True,
                            "API key required to access Todo endpoints.",
                            Schema::Object(ObjectBuilder::new().schema_type(Type::String).build()),
                        ),
                    ],
                    responses: vec![
                        json_response(
                            StatusCode::OK,
                            "Todo retrieved successfully",
                            Schema::Object(
                                ObjectBuilder::new()
                                    .property("id", ObjectBuilder::new().schema_type(Type::Integer))
                                    .required("id")
                                    .property(
                                        "title",
                                        ObjectBuilder::new().schema_type(Type::String),
                                    )
                                    .required("title")
                                    .property(
                                        "completed",
                                        ObjectBuilder::new().schema_type(Type::Boolean),
                                    )
                                    .required("completed")
                                    .build(),
                            ),
                        ),
                        json_response(
                            StatusCode::NOT_FOUND,
                            "Todo not found",
                            Schema::Object(
                                ObjectBuilder::new()
                                    .property(
                                        "error",
                                        ObjectBuilder::new().schema_type(Type::String),
                                    )
                                    .required("error")
                                    .build(),
                            ),
                        ),
                        json_response(
                            StatusCode::UNAUTHORIZED,
                            "Missing or invalid API key",
                            Schema::Object(
                                ObjectBuilder::new()
                                    .property(
                                        "error",
                                        ObjectBuilder::new().schema_type(Type::String),
                                    )
                                    .required("error")
                                    .build(),
                            ),
                        ),
                    ],
                    ..Default::default()
                })
                .handler(handlers::get_todo),
        ])
        .expect("Failed to register endpoints")
}
