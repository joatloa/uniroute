use std::{
    net::{SocketAddr, TcpListener},
    sync::mpsc,
    thread,
    time::Duration,
};

use actix_web::{App, HttpServer, web};
use axum::{Router as AxumRouter, routing::get};
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use futures_util::future::join_all;
use http::Method;
use serde::Serialize;
use tokio::{net::TcpListener as TokioTcpListener, runtime::Runtime};
use uniroute::{
    Endpoint, Router,
    adapters::{actix_adapter, axum_adapter, rocket_adapter},
};

// -------------------- JSON Benchmark --------------------

#[derive(Serialize)]
struct BenchPayload {
    id: u64,
    name: &'static str,
    active: bool,
    score: f64,
    tags: [&'static str; 3],
}

fn json_payload() -> String {
    let payload = BenchPayload {
        id: 42,
        name: "uniroute",
        active: true,
        score: 98.5,
        tags: ["rust", "http", "async"],
    };

    serde_json::to_string(&payload).unwrap()
}

async fn json_handler() -> String {
    json_payload()
}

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
                .route("/bench", web::get().to(|| async { "ok" }))
                .route("/json", web::get().to(json_handler))
        })
        .workers(2)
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
        .endpoints(vec![
            Endpoint::path("/bench")
                .method(Method::GET)
                .handler(|| async { "ok" }),
            Endpoint::path("/json")
                .method(Method::GET)
                .handler(|| async { json_payload() }),
        ])
        .unwrap();

    // ----- Server
    thread::spawn(move || {
        let server = HttpServer::new(move || {
            App::new()
                .route("/ready", web::get().to(|| async { "ready" }))
                .app_data(web::Data::new(router.clone()))
                .default_service(web::to(actix_adapter::handler))
        })
        .workers(2)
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
            .route("/bench", get(|| async { "ok" }))
            .route("/json", get(json_handler));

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
        .endpoints(vec![
            Endpoint::path("/bench")
                .method(Method::GET)
                .handler(|| async { "ok" }),
            Endpoint::path("/json")
                .method(Method::GET)
                .handler(|| async { json_payload() }),
        ])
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

// -------------------- Rocket Servers --------------------

#[rocket::get("/ready")]
fn rocket_ready() -> &'static str {
    "ready"
}

#[rocket::get("/bench")]
fn rocket_bench() -> &'static str {
    "ok"
}

#[rocket::get("/json")]
fn rocket_json() -> String {
    json_payload()
}

fn rocket_figment(port: u16) -> rocket::figment::Figment {
    rocket::Config::figment()
        .merge(("address", "127.0.0.1"))
        .merge(("port", port))
}

fn spawn_rocket_native_server() -> SocketAddr {
    // ----- Listener
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);

    // ----- Server
    thread::spawn(move || {
        let runtime = Runtime::new().unwrap();

        let rocket = rocket::custom(rocket_figment(address.port())).mount(
            "/",
            rocket::routes![rocket_ready, rocket_bench, rocket_json],
        );

        runtime.block_on(rocket.launch()).unwrap();
    });

    address
}

fn spawn_rocket_adapter_server() -> SocketAddr {
    // ----- Listener
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);

    // ----- Uniroute Router
    let router = Router::new()
        .endpoints(vec![
            Endpoint::path("/bench")
                .method(Method::GET)
                .handler(|| async { "ok" }),
            Endpoint::path("/json")
                .method(Method::GET)
                .handler(|| async { json_payload() }),
        ])
        .unwrap();

    // ----- Server
    thread::spawn(move || {
        let runtime = Runtime::new().unwrap();

        let rocket = rocket::custom(rocket_figment(address.port()))
            .mount("/", rocket::routes![rocket_ready]);

        runtime
            .block_on(rocket_adapter::serve(rocket, router))
            .unwrap();
    });

    address
}

// -------------------- Single Request Benchmarks --------------------
#[allow(clippy::too_many_arguments)]
fn adapter_comparison(
    c: &mut Criterion,
    runtime: &Runtime,
    client: &reqwest::Client,
    actix_native: SocketAddr,
    actix_adapted: SocketAddr,
    axum_native: SocketAddr,
    axum_adapted: SocketAddr,
    rocket_native: SocketAddr,
    rocket_adapted: SocketAddr,
) {
    // ----- Benchmark
    let mut group = c.benchmark_group("adapter_overhead");

    group.bench_function("actix_native", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{actix_native}/bench"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_actix_adapter", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{actix_adapted}/bench"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("axum_native", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{axum_native}/bench"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_axum_adapter", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{axum_adapted}/bench"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("rocket_native", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{rocket_native}/bench"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_rocket_adapter", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{rocket_adapted}/bench"))
                .send()
                .await
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.finish();
}

#[allow(clippy::too_many_arguments)]
fn json_comparison(
    c: &mut Criterion,
    runtime: &Runtime,
    client: &reqwest::Client,
    actix_native: SocketAddr,
    actix_adapted: SocketAddr,
    axum_native: SocketAddr,
    axum_adapted: SocketAddr,
    rocket_native: SocketAddr,
    rocket_adapted: SocketAddr,
) {
    // ----- Benchmark
    let mut group = c.benchmark_group("json_overhead");

    group.bench_function("actix_native", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{actix_native}/json"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_actix_adapter", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{actix_adapted}/json"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("axum_native", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{axum_native}/json"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_axum_adapter", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{axum_adapted}/json"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("rocket_native", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{rocket_native}/json"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.bench_function("uniroute_rocket_adapter", |b| {
        b.to_async(runtime).iter(|| async {
            let response = client
                .get(format!("http://{rocket_adapted}/json"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();

            let _ = response.bytes().await.unwrap();
        })
    });

    group.finish();
}

// -------------------- Concurrent Request Benchmarks --------------------

fn concurrent_comparison(
    c: &mut Criterion,
    runtime: &Runtime,
    client: &reqwest::Client,
    group_name: &str,
    name: &str,
    address: SocketAddr,
    path: &str,
) {
    // ----- Setup
    let url = format!("http://{address}{path}");
    let mut group = c.benchmark_group(format!("{group_name}/{name}"));

    // ----- Concurrency Levels
    for concurrency in [1, 10, 100, 500] {
        group.throughput(Throughput::Elements(concurrency as u64));

        group.bench_function(format!("{concurrency}_requests"), |b| {
            b.to_async(runtime).iter(|| async {
                // ----- Execute Concurrent Requests
                let requests = (0..concurrency).map(|_| async {
                    let response = client
                        .get(&url)
                        .send()
                        .await
                        .unwrap()
                        .error_for_status()
                        .unwrap();

                    let _ = response.bytes().await.unwrap();
                });

                join_all(requests).await;
            })
        });
    }

    group.finish();
}

// -------------------- Adapter Benchmarks --------------------

fn adapter_benchmarks(c: &mut Criterion) {
    // ----- Setup
    let runtime = Runtime::new().unwrap();

    let client = reqwest::Client::builder()
        .pool_max_idle_per_host(500)
        .tcp_nodelay(true)
        .build()
        .unwrap();

    // ----- Start Servers
    let actix_native = spawn_actix_native_server();
    let actix_adapted = spawn_actix_adapter_server();

    let axum_native = spawn_axum_native_server();
    let axum_adapted = spawn_axum_adapter_server();

    let rocket_native = spawn_rocket_native_server();
    let rocket_adapted = spawn_rocket_adapter_server();

    // ----- Wait for Servers
    for address in [
        actix_native,
        actix_adapted,
        axum_native,
        axum_adapted,
        rocket_native,
        rocket_adapted,
    ] {
        wait_until_ready(&runtime, &client, address);
    }

    // ----- Single Request Benchmarks
    adapter_comparison(
        c,
        &runtime,
        &client,
        actix_native,
        actix_adapted,
        axum_native,
        axum_adapted,
        rocket_native,
        rocket_adapted,
    );

    json_comparison(
        c,
        &runtime,
        &client,
        actix_native,
        actix_adapted,
        axum_native,
        axum_adapted,
        rocket_native,
        rocket_adapted,
    );

    // ----- Concurrent Plain Text Benchmarks

    concurrent_comparison(
        c,
        &runtime,
        &client,
        "concurrency",
        "actix_native",
        actix_native,
        "/bench",
    );
    concurrent_comparison(
        c,
        &runtime,
        &client,
        "concurrency",
        "uniroute_actix_adapter",
        actix_adapted,
        "/bench",
    );

    concurrent_comparison(
        c,
        &runtime,
        &client,
        "concurrency",
        "axum_native",
        axum_native,
        "/bench",
    );
    concurrent_comparison(
        c,
        &runtime,
        &client,
        "concurrency",
        "uniroute_axum_adapter",
        axum_adapted,
        "/bench",
    );

    concurrent_comparison(
        c,
        &runtime,
        &client,
        "concurrency",
        "rocket_native",
        rocket_native,
        "/bench",
    );
    concurrent_comparison(
        c,
        &runtime,
        &client,
        "concurrency",
        "uniroute_rocket_adapter",
        rocket_adapted,
        "/bench",
    );

    // ----- Concurrent JSON Benchmarks

    concurrent_comparison(
        c,
        &runtime,
        &client,
        "json_concurrency",
        "actix_native",
        actix_native,
        "/json",
    );
    concurrent_comparison(
        c,
        &runtime,
        &client,
        "json_concurrency",
        "uniroute_actix_adapter",
        actix_adapted,
        "/json",
    );

    concurrent_comparison(
        c,
        &runtime,
        &client,
        "json_concurrency",
        "axum_native",
        axum_native,
        "/json",
    );
    concurrent_comparison(
        c,
        &runtime,
        &client,
        "json_concurrency",
        "uniroute_axum_adapter",
        axum_adapted,
        "/json",
    );

    concurrent_comparison(
        c,
        &runtime,
        &client,
        "json_concurrency",
        "rocket_native",
        rocket_native,
        "/json",
    );
    concurrent_comparison(
        c,
        &runtime,
        &client,
        "json_concurrency",
        "uniroute_rocket_adapter",
        rocket_adapted,
        "/json",
    );
}

// -------------------- Criterion --------------------

criterion_group!(benches, adapter_benchmarks);
criterion_main!(benches);
