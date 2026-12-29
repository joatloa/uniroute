#[path = "common.rs"]
mod common;

use axum::Router as AxumRouter;
use http::Method;
use uniroute::{Endpoint, Router, adapters::axum_adapter, extract::Json};

// -------------------- Axum Adapter --------------------

#[tokio::test]
async fn axum_adapter_translates_request_and_response() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/adapter")
                .method(Method::GET)
                .handler(|| async { "adapter works" }),
        )
        .unwrap();

    let app = AxumRouter::new().fallback(axum_adapter::handler);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();

    let address = listener.local_addr().unwrap();

    // ----- Start Server
    let server = tokio::spawn(async move {
        axum_adapter::serve(listener, app, router).await.unwrap();
    });

    // ----- Execute Request
    let response = reqwest::get(format!("http://{address}/adapter"))
        .await
        .unwrap();

    let status = response.status();
    let body = response.bytes().await.unwrap();

    // ----- Verify Response
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(body.as_ref(), b"adapter works");

    server.abort();
}

#[tokio::test]
async fn axum_adapter_preserves_request_payload() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/echo")
                .method(Method::POST)
                .handler(|body: Json<serde_json::Value>| async move { body.to_string() }),
        )
        .unwrap();

    let app = AxumRouter::new().fallback(axum_adapter::handler);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();

    let address = listener.local_addr().unwrap();

    // ----- Start Server
    let server = tokio::spawn(async move {
        axum_adapter::serve(listener, app, router).await.unwrap();
    });

    // ----- Execute Request
    let response = reqwest::Client::new()
        .post(format!("http://{address}/echo"))
        .json(&serde_json::json!({"value": 5}))
        .send()
        .await
        .unwrap();

    let status = response.status();
    let body = response.bytes().await.unwrap();

    // ----- Verify Response
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(body.as_ref(), br#"{"value":5}"#);

    server.abort();
}

#[tokio::test]
async fn axum_adapter_works_over_a_connection() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = AxumRouter::new().fallback(axum_adapter::handler);
    let server = tokio::spawn(axum_adapter::serve(listener, app, common::router()));

    common::check(port, 3_000_000).await;
    server.abort();
}
