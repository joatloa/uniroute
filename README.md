# Uniroute

**A lightweight, backend-independent HTTP routing and handler framework for Rust.**

Uniroute provides a common foundation for defining HTTP routes, handlers, extractors, middleware, and application state without tying application logic to a particular HTTP server.

It separates request handling from the underlying server, allowing you to build your application around a consistent API and integrate it with a supported server through an adapter.

## Table of Contents

- [Features](#features)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [Routing](#routing)
- [Handlers](#handlers)
- [Extractors](#extractors)
  - [JSON](#json)
  - [Path Parameters](#path-parameters)
  - [Query Parameters](#query-parameters)
- [Application Data](#application-data)
  - [Shared Data](#shared-data)
  - [Worker-Local Data](#worker-local-data)
- [Middleware](#middleware)
- [Request and Response Hooks](#request-and-response-hooks)
- [OpenAPI](#openapi)
  - [Manual OpenAPI Metadata](#manual-openapi-metadata)
  - [Utoipa Integration](#utoipa-integration)
  - [OpenAPI Configuration](#openapi-configuration)
- [Adapters](#adapters)
  - [Actix Web](#actix-web)
  - [Axum](#axum)
  - [Rocket](#rocket)
  - [Adapter Architecture](#adapter-architecture)
    - [Worker Threads](#worker-threads)
- [Examples](#examples)
- [Testing](#testing)
- [Benchmarks](#benchmarks)
- [License](#license)

## Features

- **Backend-independent routing** — define routes and handlers independently of the HTTP server.
- **HTTP primitives** — built on the [`http`](https://crates.io/crates/http) ecosystem.
- **Flexible handlers** — asynchronous handlers with support for multiple extracted arguments.
- **Extractors** — deserialize JSON bodies, path parameters, and query parameters, and access headers, extensions, and application data.
- **Middleware** — compose router-level and endpoint-level middleware.
- **Request and response hooks** — run logic around request dispatch and response handling.
- **Application data** — share state across workers or create independent worker-local state.
- **Centralized error handling** — configure a handler for errors returned by the request pipeline.
- **OpenAPI generation** — generate OpenAPI documents from endpoint metadata and Utoipa definitions.
- **API reference** — serve an interactive API reference using Scalar.
- **Multiple server adapters** — integrate with Actix Web, Axum, and Rocket.

## Installation

Add Uniroute to your `Cargo.toml` and enable the adapter feature for your HTTP server.

For example, with Actix Web:

```toml
[dependencies]
uniroute = { version = "0.1.1", features = ["actix"] }
actix-web = "4"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

For Axum:

```toml
[dependencies]
uniroute = { version = "0.1.1", features = ["axum"] }
axum = "0.8"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

For Rocket:

```toml
[dependencies]
uniroute = { version = "0.1.1", features = ["rocket"] }
rocket = "0.5"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

You can enable multiple adapters by combining features:

```toml
uniroute = {
    version = "0.1.1",
    features = ["actix", "axum", "rocket"]
}
```

If you only need the backend-independent components, omit the adapter features:

```toml
[dependencies]
uniroute = "0.1.1"
```

## Quick Start

The following example creates a small HTTP server using Uniroute and Actix Web.

```rust
use actix_web::{web, App, HttpServer};
use uniroute::{
    adapters::actix_adapter,
    Endpoint,
    HttpResponse,
    Method,
    Router,
};

async fn hello() -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "message": "Hello from Uniroute!"
        }))
        .unwrap()
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(hello),
        )
        .unwrap();

    HttpServer::new(move || {
        let router = web::Data::new(router.worker());

        App::new()
            .app_data(router)
            .default_service(web::route().to(actix_adapter::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

Run the application:

```bash
cargo run
```

The endpoint is available at:

```text
GET http://127.0.0.1:8080/
```

Uniroute owns the routing and handler logic, while Actix Web provides the HTTP server.

## Routing

Routes are defined using `Endpoint` and registered with a `Router`.

```rust
use uniroute::{Endpoint, Method, Router};

let router = Router::new()
    .endpoints(vec![
        Endpoint::path("/health")
            .method(Method::GET)
            .handler(health),

        Endpoint::path("/users")
            .methods([Method::GET, Method::POST])
            .handler(users),
    ])
    .expect("Failed to register endpoints");
```

An endpoint can define:

- A path.
- One or more HTTP methods.
- An asynchronous handler.
- Endpoint-level middleware.
- Optional OpenAPI metadata.

The router validates endpoint registration and reports errors such as duplicate method registrations.

## Handlers

Handlers are asynchronous functions that receive their arguments through Uniroute's extractor system.

```rust
use uniroute::{HttpResponse, SharedData};

async fn get_application_name(
    name: SharedData<String>,
) -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "name": name.as_str()
        }))
        .unwrap()
}
```

Handlers can use multiple extractors, allowing request data and application state to be accessed directly through function arguments.

## Extractors

Uniroute provides extractors for common request data.

| Extractor | Description |
|---|---|
| `Json<T>` | Deserializes a JSON request body. |
| `Path<T>` | Deserializes path parameters. |
| `Query<T>` | Deserializes query parameters. |
| `Headers` | Provides access to request headers. |
| `Extension<T>` | Extracts a typed request extension. |
| `SharedData<T>` | Extracts application data shared across workers. |
| `WorkerData<T>` | Extracts application data owned by a single worker. |
| `Method` | Extracts the HTTP method. |
| `http::Uri` | Extracts the request URI. |
| `HttpRequest` | Provides access to the request. |
| `()` | Represents an empty extraction. |

### JSON

```rust
use serde::Deserialize;
use uniroute::{extract::Json, HttpResponse};

#[derive(Deserialize)]
struct CreateUser {
    name: String,
}

async fn create_user(
    Json(user): Json<CreateUser>,
) -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "created": user.name
        }))
        .unwrap()
}
```

### Path Parameters

```rust
use serde::Deserialize;
use uniroute::extract::Path;

#[derive(Deserialize)]
struct UserPath {
    id: u32,
}

async fn get_user(
    Path(params): Path<UserPath>,
) {
    println!("User ID: {}", params.id);
}
```

### Query Parameters

```rust
use serde::Deserialize;
use uniroute::extract::Query;

#[derive(Deserialize)]
struct Pagination {
    page: Option<u32>,
    limit: Option<u32>,
}

async fn list_users(
    Query(params): Query<Pagination>,
) {
    println!("Page: {:?}", params.page);
    println!("Limit: {:?}", params.limit);
}
```

## Application Data

Uniroute supports two kinds of application data.

### Shared Data

Shared data is stored behind `Arc` and can be accessed by all workers.

Register it with `app_data`:

```rust
let router = Router::new()
    .app_data("Application configuration".to_string());
```

Extract it using `SharedData<T>`:

```rust
use uniroute::SharedData;

async fn handler(
    config: SharedData<String>,
) {
    println!("{config}");
}
```

### Worker-Local Data

Worker-local data is stored behind `Rc`. Each worker receives its own instance, which means the data does not need to implement `Send` or `Sync`.

Register it with `app_data_factory`:

```rust
use std::cell::RefCell;

let router = Router::new()
    .app_data_factory(|| RefCell::new(0_usize));
```

Extract it using `WorkerData<T>`:

```rust
use std::cell::RefCell;
use uniroute::WorkerData;

async fn handler(
    counter: WorkerData<RefCell<usize>>,
) {
    *counter.borrow_mut() += 1;
}
```

Factories are executed when a worker router is initialized, providing independent state for each worker.

## Middleware

Middleware can be registered globally on the router or on individual endpoints.

Router-level middleware:

```rust
let router = Router::new()
    .middleware(logger)
    .middleware(response_header);
```

Endpoint-level middleware:

```rust
let endpoint = Endpoint::path("/private")
    .method(Method::GET)
    .middleware(authentication)
    .handler(private_handler);
```

Middleware receives the request, payload, and a `Next` continuation. It can inspect or modify the request, call the next middleware or handler, and inspect or modify the resulting response.

Middleware executes in registration order, with the first registered middleware wrapping the subsequent middleware.

## Request and Response Hooks

Uniroute provides hooks for running logic around request processing.

- `on_request` runs before route dispatch and can inspect the incoming request or short-circuit processing with a response.
- `on_response` runs after successful handler execution and can inspect or modify the response.
- `on_error` handles errors returned by the request pipeline and produces a response.

These hooks can be configured on the router.

## OpenAPI

Uniroute supports generating OpenAPI documents from registered endpoint metadata and Utoipa definitions.

### Manual OpenAPI Metadata

Endpoints can be configured with OpenAPI metadata using `open_api`.

This allows you to describe operations, parameters, request bodies, and responses without relying on procedural macros.

### Utoipa Integration

Uniroute re-exports Utoipa and supports integrating operations defined with Utoipa's `#[utoipa::path]` macro.

A marker type can associate a generated operation with an endpoint:

```rust
pub struct GetUserPath;

#[utoipa::path(
    get,
    path = "/users/{id}",
    impl_for = GetUserPath,
    responses(
        (status = 200, description = "User found")
    )
)]
async fn get_user() {
    // Handler implementation
}
```

Register the operation with its endpoint:

```rust
Endpoint::path("/users/{id}")
    .method(Method::GET)
    .handler(get_user)
    .utoipa_path::<GetUserPath>()
```

Utoipa can also generate a complete OpenAPI document containing schemas, tags, security definitions, and other document-level metadata.

That document can be supplied to the router and combined with registered endpoint operations.

### OpenAPI Configuration

Configure the document and its built-in routes:

```rust
use uniroute::{OpenApiConfig, Router};

let router = Router::new()
    .openapi_config(
        OpenApiConfig::new("My API", "1.0.0")
            .reference_path("/api/reference")
            .json_path("/api/openapi.json"),
    );
```

By default, Uniroute provides:

| Route | Description |
|---|---|
| `GET /api/openapi.json` | Generated OpenAPI document. |
| `GET /api/reference` | Scalar API reference. |

The reference route uses the generated JSON document.

You can disable the built-in routes with the available configuration methods:

```rust
OpenApiConfig::new("My API", "1.0.0")
    .without_reference()
    .without_json();
```

You can also disable OpenAPI routes entirely with `disabled()`.

## Adapters

Uniroute is independent of the HTTP server used to accept connections. Adapters translate framework-specific requests and responses into Uniroute's backend-independent request and response types.

The following adapters are available:

| Adapter | Cargo feature | Framework |
|---|---|---|
| Actix Web | `actix` | Actix Web 4 |
| Axum | `axum` | Axum 0.8 |
| Rocket | `rocket` | Rocket 0.5 |

### Actix Web

The Actix Web adapter uses Actix's default service to forward requests to Uniroute.

```rust
use actix_web::{web, App, HttpServer};
use uniroute::adapters::actix_adapter;

HttpServer::new(move || {
    let worker = web::Data::new(router.worker());

    App::new()
        .app_data(worker)
        .default_service(web::route().to(actix_adapter::handler))
})
```

Initialize the worker router inside the server factory. This creates a separate Uniroute worker for each Actix worker, with its own worker-local application data.

Uniroute executes on Actix's existing worker threads. The adapter does not create a separate pool of Uniroute worker threads.

Native Actix routes can be registered alongside the Uniroute default service.

### Axum

The Axum adapter accepts an existing Axum application and a Uniroute router. Requests handled by native Axum routes remain in Axum; requests reaching the fallback are forwarded to Uniroute.

```rust
use axum::{routing::get, Router as AxumRouter};
use tokio::net::TcpListener;
use uniroute::adapters::axum_adapter;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let router = /* configure Uniroute router */;

    let app = AxumRouter::new()
        .route("/health", get(|| async { "OK" }))
        .fallback(axum_adapter::handler);

    let listener = TcpListener::bind("127.0.0.1:8080").await?;

    axum_adapter::serve(listener, app, router).await
}
```

The adapter runs Uniroute workers on dedicated OS threads, each with its own current-thread Tokio runtime and `LocalSet`. This allows Uniroute handlers and middleware to use non-`Send` futures and worker-local application data without requiring the application to manage these execution contexts itself.

By default, one Uniroute worker is started. Use `serve_with_workers` to configure multiple workers:

```rust
axum_adapter::serve_with_workers(listener, app, router, 4).await?;
```

Uniroute workers run independently of Axum's Tokio runtime threads. Increasing Axum's runtime thread count does not automatically increase the number of Uniroute workers.

### Rocket

The Rocket adapter mounts Uniroute fallback routes alongside native Rocket routes.

```rust
use rocket::{Build, Rocket};
use uniroute::{adapters::rocket_adapter, Router};

#[rocket::main]
async fn main() -> Result<(), rocket::Error> {
    let router = /* configure Uniroute router */;

    let rocket: Rocket<Build> = rocket::build();

    rocket_adapter::serve(rocket, router).await?;

    Ok(())
}
```

The adapter runs Uniroute workers on dedicated OS threads, each with its own current-thread Tokio runtime and `LocalSet`. This allows Rocket to retain its normal asynchronous server lifecycle while Uniroute supports non-`Send` handlers, middleware, and worker-local state.

By default, one Uniroute worker is started. Use `serve_with_workers` to configure multiple workers:

```rust
rocket_adapter::serve_with_workers(rocket, router, 4).await?;
```

Native Rocket routes take precedence over the Uniroute fallback routes.

Rocket request bodies are read using Rocket's configured `limits.bytes` setting.

### Adapter Architecture

All adapters provide the same Uniroute routing and handler behavior while adapting the HTTP server integration.

The adapters share the internal request-processing bridge where applicable, while keeping framework-specific request extraction, body streaming, response conversion, and server lifecycle management in their respective modules.

### Worker Threads

Uniroute supports worker-local execution to allow handlers and middleware to use non-`Send` futures and application data.

The way workers are managed depends on the adapter:

| Adapter | Thread management |
|---|---|
| Actix Web | Uses Actix's existing worker threads. |
| Axum | Runs Uniroute workers on dedicated OS threads. |
| Rocket | Runs Uniroute workers on dedicated OS threads. |

For Axum and Rocket, each Uniroute worker has its own current-thread Tokio runtime, `LocalSet`, and worker-local application data. The number of Uniroute workers can be configured independently using `serve_with_workers`.

For example, running Axum with eight Tokio runtime threads and four Uniroute workers results in eight Axum runtime threads plus four dedicated Uniroute worker threads.

Configuring the backend's thread count does not automatically change the number of Uniroute workers.

Shared application data registered with `app_data` remains shared across workers, while data registered with `app_data_factory` is initialized independently for each worker.</WritingBlock>

## Examples

The repository includes runnable examples:

| Example | Description |
|---|---|
| [`examples/actix-web`](examples/actix-web) | Basic Actix Web integration. |
| [`examples/axum`](examples/axum) | Basic Axum integration. |
| [`examples/rocket`](examples/rocket) | Basic Rocket integration. |
| [`examples/openapi-manual`](examples/openapi-manual) | OpenAPI documentation using manual endpoint metadata. |
| [`examples/openapi-macros`](examples/openapi-macros) | OpenAPI documentation using Utoipa macros. |

Run an example from the repository root:

```bash
cargo run -p uniroute-actix-web-example
```

Use the package name declared in the corresponding example's `Cargo.toml` when running other examples.

## Testing

Run the test suite with all features enabled:

```bash
cargo test --all-features
```

The integration tests cover routing, handlers, extractors, middleware, hooks, application data, responses, OpenAPI generation, and the available server adapters.

## Benchmarks

Uniroute includes Criterion benchmarks for evaluating adapter overhead.

Run the benchmarks with:

```bash
cargo bench --all-features --bench adapters
```

The benchmarks compare the cost of using Uniroute through its adapters against using the underlying frameworks directly.

## License

See the repository's license file for the applicable license.
