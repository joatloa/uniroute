#[path = "common.rs"]
mod common;

use std::{net::TcpListener, time::Duration};

use http::Method;
use serde_json::{Value, json};
use uniroute::{Endpoint, Router, adapters::rocket_adapter, extract::Json};

// -------------------- Helpers --------------------

async fn execute_request(
    router: Router,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> (reqwest::StatusCode, bytes::Bytes) {
    // ----- Setup
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let figment = rocket::Config::figment()
        .merge(("address", "127.0.0.1"))
        .merge(("port", port));

    let (shutdown_sender, shutdown_receiver) = tokio::sync::oneshot::channel();

    let rocket = rocket::custom(figment).attach(rocket::fairing::AdHoc::on_liftoff(
        "Test shutdown",
        move |rocket| {
            let shutdown = rocket.shutdown();

            Box::pin(async move {
                tokio::spawn(async move {
                    if shutdown_receiver.await.is_ok() {
                        shutdown.notify();
                    }
                });
            })
        },
    ));

    let client = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{port}{path}");

    // ----- Start Server
    let server = tokio::spawn(async move { rocket_adapter::serve(rocket, router).await });

    // ----- Execute Request
    let request = async {
        for _ in 0..100 {
            let mut request = client.request(method.clone(), &url);

            if let Some(body) = &body {
                request = request.json(body);
            }

            match request.send().await {
                Ok(response) => {
                    let status = response.status();
                    let body = response.bytes().await.unwrap();

                    return Some((status, body));
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
        }

        None
    };

    let result = request.await;

    // ----- Shutdown Server
    let _ = shutdown_sender.send(());

    server
        .await
        .expect("Rocket server task panicked")
        .expect("Rocket server exited unexpectedly");

    result.expect("Rocket server did not become available")
}

// -------------------- Rocket Adapter --------------------

#[tokio::test(flavor = "current_thread")]
async fn rocket_adapter_translates_request_and_response() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/adapter")
                .method(Method::GET)
                .handler(|| async { "adapter works" }),
        )
        .unwrap();

    // ----- Execute request
    let (status, body) = execute_request(router, reqwest::Method::GET, "/adapter", None).await;

    // ----- Verify Response
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(body.as_ref(), b"adapter works");
}

#[tokio::test(flavor = "current_thread")]
async fn rocket_adapter_preserves_request_payload() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/echo")
                .method(Method::POST)
                .handler(|body: Json<Value>| async move { body.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let (status, body) = execute_request(
        router,
        reqwest::Method::POST,
        "/echo",
        Some(json!({"value": 5})),
    )
    .await;

    // ----- Verify Response
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(body.as_ref(), br#"{"value":5}"#);
}

#[tokio::test]
async fn rocket_adapter_works_over_a_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let figment = rocket::Config::figment()
        .merge(("address", "127.0.0.1"))
        .merge(("port", port));
    let (ready_sender, ready) = tokio::sync::oneshot::channel();
    let rocket =
        rocket::custom(figment).attach(rocket::fairing::AdHoc::on_liftoff("Ready", |rocket| {
            Box::pin(async move {
                let _ = ready_sender.send(rocket.shutdown());
            })
        }));
    let server = tokio::spawn(rocket_adapter::serve(rocket, common::router()));
    let shutdown = ready.await.unwrap();

    // Rocket's default limit is 8 KiB.
    common::check(port, 8192).await;

    // A body that Rocket cuts off is not mistaken for a complete one.
    let response = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/stream"))
        .body(vec![0; 8193])
        .send()
        .await
        .unwrap();
    assert!(
        response
            .bytes()
            .await
            .map_or(true, |body| body.len() <= 8192)
    );

    shutdown.notify();
    server.await.unwrap().unwrap();
}
