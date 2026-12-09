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
- [Examples](#examples)
- [Performance](#performance)
- [License](#license)

## Features

- **Backend-independent routing** — define routes and handlers independently of the HTTP server.
- **HTTP primitives** — built on the [`http`](https://crates.io/crates/http) ecosystem.
- **Flexible handlers** — asynchronous handlers with support for multiple extracted arguments.
- **Extractors** — deserialize JSON bodies, path parameters, and query parameters, and access headers, extensions, and application data.
- **Middleware** — compose router-level and endpoint-level middleware.
- **Request and response hooks** — run logic around request dispatch and response handling.
- **Shared application data** — store application state in an `Arc`-backed container accessible across requests and router clones.
- **Centralized error handling** — configure a handler for errors returned by the request pipeline.
- **OpenAPI generation** — generate OpenAPI documents from endpoint metadata and Utoipa definitions.
- **API reference** — serve an interactive API reference using Scalar.
- **Multiple server adapters** — integrate with Actix Web, Axum, and Rocket.

## Installation

Add Uniroute to your `Cargo.toml` and enable the adapter feature for your HTTP server.

For example, with Actix Web:

```toml
[dependencies]
uniroute = { version = "0.2.4", features = ["actix"] }
actix-web = "4"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

For Axum:

```toml
[dependencies]
uniroute = { version = "0.2.4", features = ["axum"] }
axum = "0.8"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

For Rocket:

```toml
[dependencies]
uniroute = { version = "0.2.4", features = ["rocket"] }
rocket = "0.5"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

You can enable multiple adapters by combining features:

```toml
uniroute = {
    version = "0.2.4",
    features = ["actix", "axum", "rocket"]
}
```

If you only need the backend-independent components, omit the adapter features:

```toml
[dependencies]
uniroute = "0.2.4"
```

## Quick Start

The following example creates a small HTTP server using Uniroute and Actix Web.

```rust
use actix_web::{web, App, HttpServer};
use uniroute::{
    adapters::actix_adapter,
    Endpoint,
    Method,
    Router,
};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "Hello from Uniroute!" }),
        )
        .unwrap();

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(router.clone()))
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

Handlers can return any type implementing `ToResponse`. This includes strings, byte buffers, `HttpResponse`, `HttpResponseBuilder`, `Option<T>`, and `Result<T, E>`, as well as custom response types.

```rust
use uniroute::{extract::Data, HttpResponse};

async fn get_application_name(
    name: Data<String>,
) -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "name": name.as_str()
        }))
}

async fn hello() -> &'static str {
    "Hello, world!"
}

async fn get_user() -> Option<String> {
    Some("Alice".to_string())
}

async fn create_user() -> Result<HttpResponse, HttpResponse> {
    Ok(HttpResponse::Created().body("User created"))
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
| `Data<T>` | Extracts shared application data. |
| `Method` | Extracts the HTTP method. |
| `Uri` | Extracts the request URI. |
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

Uniroute supports shared application data registered directly on the router.

Application data is stored in an `Arc`-backed container, allowing values to be shared across requests and router clones without cloning the underlying data.

Register application data with `app_data`:

```rust
let router = Router::new()
    .app_data("Application configuration".to_string());
```

Extract it using `Data<T>`:

```rust
use uniroute::extract::Data;

async fn handler(
    config: Data<String>,
) {
    println!("{config}");
}
```

`Data<T>` provides access to the stored value through dereferencing and shares ownership through an `Arc<T>`.

The registered type must implement `Send + Sync + 'static`.

Router clones share the same application data as long as they refer to the same underlying router configuration.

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
    App::new()
        .app_data(web::Data::new(router.clone()))
        .default_service(web::route().to(actix_adapter::handler))
})
```

The router is shared through `web::Data`. Actix manages its own worker threads and server lifecycle.

Native Actix routes can be registered alongside the Uniroute default service. Requests matching native routes are handled by Actix, while other requests are forwarded to Uniroute.

### Axum

The Axum adapter accepts an existing Axum application and a Uniroute router. Requests handled by native Axum routes remain in Axum; requests reaching the fallback are forwarded to Uniroute.

```rust
use axum::{routing::get, Router as AxumRouter};
use tokio::net::TcpListener;
use uniroute::{adapters::axum_adapter, Router};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let router = Router::new();

    let app = AxumRouter::new()
        .route("/health", get(|| async { "OK" }))
        .fallback(axum_adapter::handler);

    let listener = TcpListener::bind("127.0.0.1:8080").await?;

    axum_adapter::serve(listener, app, router).await
}
```

Axum manages the server runtime and its worker threads. Uniroute processes requests through the same router API without requiring a separate Uniroute worker pool.

### Rocket

The Rocket adapter mounts Uniroute fallback routes alongside native Rocket routes.

```rust
use rocket::{Build, Rocket};
use uniroute::{adapters::rocket_adapter, Router};

#[rocket::main]
async fn main() -> Result<(), rocket::Error> {
    let router = Router::new();

    let rocket: Rocket<Build> = rocket::build();

    rocket_adapter::serve(rocket, router).await?;

    Ok(())
}
```

Rocket retains its normal asynchronous server lifecycle, while Uniroute processes requests through its standard routing pipeline.

Native Rocket routes take precedence over the Uniroute fallback routes.

Rocket request bodies are read using Rocket's configured `limits.bytes` setting.

### Adapter Architecture

All adapters provide the same Uniroute routing and handler behavior while adapting the HTTP server integration.

Each adapter is responsible for translating incoming requests, forwarding them to `Router::handle`, and converting the resulting response back into the server framework's response type.

The adapters account for differences in request-body handling:

- **Actix Web** buffers incoming payloads before passing them to Uniroute because Actix's payload stream is not `Send`.
- **Axum** can forward its request body stream directly.
- **Rocket** reads the incoming request body before passing it to Uniroute.

Response bodies are forwarded through the respective adapter, with streaming supported where the underlying framework allows it.

The adapters do not introduce a separate Uniroute worker pool. Thread and runtime configuration remain the responsibility of the underlying HTTP server.

Support for native framework routes alongside Uniroute routes exists for all adapters.

## Examples

The repository includes runnable examples:

| Example | Description |
|---|---|
| [`examples/actix-web`](examples/actix-web) | Basic Actix Web integration. |
| [`examples/axum`](examples/axum) | Basic Axum integration. |
| [`examples/rocket`](examples/rocket) | Basic Rocket integration. |
| [`examples/openapi-manual`](examples/openapi-manual) | OpenAPI documentation using manual endpoint metadata. |
| [`examples/openapi-macros`](examples/openapi-macros) | OpenAPI documentation using Utoipa macros. |

Agreed. Relative overhead is more meaningful and makes the comparison less dependent on the machine's raw performance.

I'd present the benchmark results as percentages:

## Performance

Uniroute introduces some additional overhead compared with using each framework's native routing directly. The following benchmarks compare native framework handlers against handlers routed through Uniroute.

### Adapter overhead

| Framework | Native | Uniroute | Additional latency | Relative overhead |
|---|---:|---:|---:|---:|
| Actix Web | 219.28 µs | 291.61 µs | 72.33 µs | +33.0% |
| Axum | 220.48 µs | 246.83 µs | 26.35 µs | +12.0% |
| Rocket | 264.32 µs | 340.68 µs | 76.36 µs | +28.9% |

### JSON request overhead

| Framework | Native | Uniroute | Additional latency | Relative overhead |
|---|---:|---:|---:|---:|
| Actix Web | 221.84 µs | 291.82 µs | 69.98 µs | +31.5% |
| Axum | 225.61 µs | 244.17 µs | 18.56 µs | +8.2% |
| Rocket | 267.64 µs | 345.47 µs | 77.83 µs | +29.1% |

## License

See the repository's license file for the applicable license.
