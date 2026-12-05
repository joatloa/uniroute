use std::{
    net::{SocketAddr, TcpListener},
    sync::mpsc,
    thread,
    time::Duration,
};

use actix_web::{App, HttpServer, web};
use axum::{Router as AxumRouter, routing::get};
use criterion::{Criterion, criterion_group, criterion_main};
use http::Method;
use tokio::{net::TcpListener as TokioTcpListener, runtime::Runtime};
use uniroute::{
    Endpoint, Router,
    adapters::{actix_adapter, axum_adapter},
};

// -------------------- Server Helpers --------------------
fn wait_until_ready(runtime: &Runtime, client: &reqwest::Client, address: SocketAddr) {
    // ----- Wait for Server
    for _ in 0..100 {
        let ready = runtime.block_on(async {
            client
                .get(format!("http://{address}/ready"))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
        });

        if ready {
            return;
        }

        thread::sleep(Duration::from_millis(50));
    }

    panic!("Server at {address} did not become ready");
}

// -------------------- Actix Servers --------------------
fn spawn_actix_native_server() -> SocketAddr {
    // ----- Listener
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();

    // ----- Server
    thread::spawn(move || {
        let server = HttpServer::new(|| {
            App::new()
                .route("/ready", web::get().to(|| async { "ready" }))
                .route("/native", web::get().to(|| async { "ok" }))
        })
        .listen(listener)
        .unwrap()
        .run();

        actix_web::rt::System::new().block_on(server).unwrap();
    });

    address
}
fn spawn_actix_adapter_server() -> SocketAddr {
    // ----- Listener
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();

    // ----- Uniroute Router
    let router = Router::new()
        .endpoint(
            Endpoint::path("/uniroute")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    // ----- Server
    thread::spawn(move || {
        let server = HttpServer::new(move || {
            let worker = web::Data::new(router.worker());

            App::new()
                .route("/ready", web::get().to(|| async { "ready" }))
                .app_data(worker)
                .default_service(web::to(actix_adapter::handler))
        })
        .listen(listener)
        .unwrap()
        .run();

        actix_web::rt::System::new().block_on(server).unwrap();
    });

    address
}

// -------------------- Axum Servers --------------------
fn spawn_axum_native_server() -> SocketAddr {
    // ----- Setup
    let (sender, receiver) = mpsc::channel();

    // ----- Server
    thread::spawn(move || {
        let runtime = Runtime::new().unwrap();

        let app = AxumRouter::new()
            .route("/ready", get(|| async { "ready" }))
            .route("/native", get(|| async { "ok" }));

        let listener =
            runtime.block_on(async { TokioTcpListener::bind("127.0.0.1:0").await.unwrap() });

        let address = listener.local_addr().unwrap();
        sender.send(address).unwrap();

        runtime.block_on(async {
            axum::serve(listener, app).await.unwrap();
        });
    });

    receiver.recv().unwrap()
}
fn spawn_axum_adapter_server() -> SocketAddr {
    // ----- Setup
    let (sender, receiver) = mpsc::channel();

    // ----- Uniroute Router
    let router = Router::new()
        .endpoint(
            Endpoint::path("/uniroute")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    // ----- Server
    thread::spawn(move || {
        let runtime = Runtime::new().unwrap();

        let app = AxumRouter::new()
            .route("/ready", get(|| async { "ready" }))
            .fallback(axum_adapter::handler);

        let listener =
            runtime.block_on(async { TokioTcpListener::bind("127.0.0.1:0").await.unwrap() });

        let address = listener.local_addr().unwrap();
        sender.send(address).unwrap();

        runtime.block_on(async {
            axum_adapter::serve(listener, app, router).await.unwrap();
        });
    });

    receiver.recv().unwrap()
}

// -------------------- Adapter Overhead --------------------

fn adapter_comparison(c: &mut Criterion) {
    // ----- Setup
    let runtime = Runtime::new().unwrap();
    let client = reqwest::Client::new();

    // ----- Start Servers
    let actix_native = spawn_actix_native_server();
    let actix_adapted = spawn_actix_adapter_server();

    let axum_native = spawn_axum_native_server();
    let axum_adapted = spawn_axum_adapter_server();

    // ----- Wait for Servers
    for address in [actix_native, actix_adapted, axum_native, axum_adapted] {
        wait_until_ready(&runtime, &client, address);
    }

    // ----- Benchmark
    let mut group = c.benchmark_group("adapter_overhead");

    group.bench_function("actix_native", |b| {
        b.to_async(&runtime).iter(|| async {
            let response = client
                .get(format!("http://{actix_native}/native"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_actix_adapter", |b| {
        b.to_async(&runtime).iter(|| async {
            let response = client
                .get(format!("http://{actix_adapted}/uniroute"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("axum_native", |b| {
        b.to_async(&runtime).iter(|| async {
            let response = client
                .get(format!("http://{axum_native}/native"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_axum_adapter", |b| {
        b.to_async(&runtime).iter(|| async {
            let response = client
                .get(format!("http://{axum_adapted}/uniroute"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.finish();
}

// -------------------- Criterion --------------------

criterion_group!(benches, adapter_comparison);
criterion_main!(benches);
