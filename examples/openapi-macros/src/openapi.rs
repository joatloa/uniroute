use utoipa::OpenApi;

use crate::models::{ErrorResponse, HealthResponse, Todo};

#[derive(OpenApi)]
#[openapi(
    components(
        schemas(
            Todo,
            HealthResponse,
            ErrorResponse
        )
    ),
    tags(
        (name = "Health", description = "Health check endpoints"),
        (name = "Todos", description = "Todo management endpoints")
    ),
    info(
        title = "Uniroute Todo API",
        version = "0.1.0",
        description = "An example Todo API built with Uniroute and Utoipa.",
        license(
            name = "MIT",
            identifier = "MIT"
        )
    )
)]
pub struct ApiDoc;
