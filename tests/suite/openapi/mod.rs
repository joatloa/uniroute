use serde_json::Value;
use uniroute::{Endpoint, Method, OpenApiMetadata, Router};

mod config;
mod documents;
mod operations;
mod routes;
mod utoipa_operations;

// -------------------- Helpers --------------------

/// Creates a GET endpoint with the supplied OpenAPI metadata.
fn endpoint(path: &str, metadata: OpenApiMetadata) -> Endpoint {
    Endpoint::path(path)
        .method(Method::GET)
        .handler(|| async { "ok" })
        .open_api(metadata)
}

/// Generates the router's document as JSON.
fn generate(router: &Router) -> Value {
    serde_json::to_value(router.openapi("Example", "1").unwrap()).unwrap()
}
