use axum::{routing::get, Router as AxumRouter};
use uniroute::adapters::axum_adapter;

use crate::handlers::{axum_health, index};

mod handlers;
mod middleware;
mod models;
mod router;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    // ----- Uniroute Router
    let router = router::create_router();

    // ----- Axum Router
    let app = AxumRouter::new()
        .route("/", get(index))
        .route("/axum-health", get(axum_health))
        .fallback(axum_adapter::handler);

    // ----- Start Server
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;

    println!("Listening on http://127.0.0.1:3000");

    // Provides the peer address. When calling `axum::serve` directly, use
    // `into_make_service_with_connect_info::<SocketAddr>()` instead.
    axum_adapter::serve(listener, app, router).await
}
