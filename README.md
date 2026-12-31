# Uniroute

**A backend-independent HTTP routing and handler layer for Rust.**

Uniroute lets library authors and application teams define HTTP routes, handlers, extractors, middleware, application data, and OpenAPI metadata without making that HTTP API depend on one server framework. An adapter connects the Uniroute router to an existing Actix Web, Axum, or Rocket application.

The distinction is deliberate: **Uniroute owns the route and handler pipeline; the host framework owns the server lifecycle.** You can keep a reusable HTTP API in a library and let an application choose how it accepts connections, or combine Uniroute routes with native routes from the host framework.

Uniroute is not intended to replace a complete web server or to hide the framework that starts your application. It is most useful when you want the same routing and handler layer to work across more than one HTTP backend, or when you are publishing a library that should not require downstream users to adopt a specific server framework.

## Contents

- [Why Uniroute?](#why-uniroute)
- [Features](#features)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Routing and handlers](#routing-and-handlers)
  - [Handler return values](#handler-return-values)
  - [Composing routers](#composing-routers)
- [Extractors](#extractors)
  - [A realistic endpoint](#a-realistic-endpoint)
  - [Handling extraction failures](#handling-extraction-failures)
  - [Request body limit](#request-body-limit)
- [Application data](#application-data)
- [Middleware](#middleware)
- [Request and response hooks](#request-and-response-hooks)
- [OpenAPI](#openapi)
  - [Manual metadata](#manual-metadata)
  - [Utoipa path operations](#utoipa-path-operations)
  - [Document and reference routes](#document-and-reference-routes)
- [Testing](#testing)
  - [Building requests](#building-requests)
  - [Application data and router middleware](#application-data-and-router-middleware)
  - [Reading response bodies](#reading-response-bodies)
- [Server adapters](#server-adapters)
  - [Actix Web](#actix-web)
  - [Axum](#axum)
  - [Rocket](#rocket)
  - [Combining adapters](#combining-adapters)
- [Examples](#examples)
- [Performance](#performance)
  - [Adapter overhead](#adapter-overhead)
  - [JSON request overhead](#json-request-overhead)
  - [Concurrent throughput](#concurrent-throughput)
- [License](#license)

## Why Uniroute?

A library that exposes an HTTP API often has to choose between depending directly on a web framework or implementing routing and request handling itself. Both choices can make the library harder to reuse:

- A framework-specific handler type couples the library's public API to that framework.
- Duplicating route definitions for several frameworks creates multiple versions of the same API.
- Requiring downstream applications to use one server framework can be an unnecessary integration constraint.

Uniroute provides a common request/response model and routing pipeline. The library can define its endpoints once, while the host application chooses the adapter and server framework.

Choose a framework directly when you want its full ecosystem and do not need a separate backend-independent routing layer. Choose Uniroute when separating the HTTP API definition from the server integration is valuable.

## Features

- **Backend-independent routing:** register paths, methods, handlers, and endpoint middleware without framework-specific handler types.
- **Typed extraction:** read JSON bodies, path and query parameters, headers, request extensions, and router application data.
- **Composable middleware:** wrap the complete router or an individual endpoint.
- **Request lifecycle hooks:** intercept a request, transform a successful handler response, and centralize pipeline errors.
- **Response conversion:** return strings, bytes, `HttpResponse`, `http::Response`, `Option`, or `Result` values from handlers.
- **Shared state:** register `Send + Sync + 'static` application values and access them through `Data<T>`.
- **OpenAPI:** combine manual endpoint metadata, Utoipa path operations, and an imported Utoipa document.
- **Adapters:** integrate with Actix Web 4, Axum 0.8, or Rocket 0.5.4+.

## Installation

Uniroute uses Rust 2024 edition and requires Rust 1.100 or newer. The adapter features are optional; the default feature set is empty.

Add the crate and enable the adapter used by your server. For example, an Actix application:

```toml
[dependencies]
uniroute = { version = "0.3.0", features = ["actix"] }
actix-web = "4"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

For Axum:

```toml
[dependencies]
uniroute = { version = "0.3.0", features = ["axum"] }
axum = "0.8"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

For Rocket:

```toml
[dependencies]
uniroute = { version = "0.3.0", features = ["rocket"] }
rocket = "0.5"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

You can enable more than one adapter by combining feature names:

```toml
uniroute = { version = "0.3.0", features = ["actix", "axum", "rocket"] }
```

If you only need to build a router or use Uniroute's request, extractor, and response types from another integration, omit the adapter features:

```toml
uniroute = "0.3.0"
```

Enabling an Uniroute adapter feature makes that adapter available inside Uniroute. Add the corresponding framework crate as a direct dependency when your application also imports its APIs (for example, `actix_web::App` or `axum::Router`).

## Quick start

The following example defines a framework-independent health endpoint and serves it through Actix Web. The route and handler are ordinary Uniroute code; only the last part is Actix-specific.

```rust
use actix_web::{web, App, HttpServer};
use uniroute::{adapters::actix_adapter, Endpoint, HttpResponse, Method, Router};

fn build_api() -> Router {
    Router::new()
        .endpoint(
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(|| async {
                    HttpResponse::Ok().json(&serde_json::json!({
                        "status": "ok"
                    }))
                }),
        )
        .expect("valid route configuration")
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let router = web::Data::new(build_api());

    HttpServer::new(move || {
        App::new()
            .app_data(router.clone())
            .default_service(web::to(actix_adapter::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

Run the application and request `GET http://127.0.0.1:8080/health`. Actix accepts the connection and forwards unmatched requests to the adapter; Uniroute performs the route matching and invokes the endpoint handler.

`Router::new()` also enables the built-in OpenAPI routes by default. See [OpenAPI](#openapi) to configure or disable them.

## Routing and handlers

An [`Endpoint`](https://docs.rs/uniroute/latest/uniroute/struct.Endpoint.html) defines a route path, its handler, and optional method restrictions, endpoint middleware, and OpenAPI metadata. Register endpoints on a [`Router`](https://docs.rs/uniroute/latest/uniroute/struct.Router.html):

```rust
use uniroute::{Endpoint, HttpResponse, Method, Router};

async fn health() -> HttpResponse {
    HttpResponse::Ok().body("healthy")
}

async fn list_users() -> HttpResponse {
    HttpResponse::Ok().json(&serde_json::json!([
        { "id": 1, "name": "Ada" },
        { "id": 2, "name": "Grace" }
    ]))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(health),
        )?
        .endpoint(
            Endpoint::path("/users")
                .method(Method::GET)
                .handler(list_users),
        )?;

    // ...
}
```

An endpoint must have at least one HTTP method. Calling `Endpoint::method` or `Endpoint::methods` sets the allowed methods; each call replaces the previous method list. The router returns a [`RouteError`](https://docs.rs/uniroute/latest/uniroute/enum.RouteError.html) for an empty method list, duplicate methods, a conflicting path/method registration, invalid path patterns, or mismatched Utoipa metadata.

Different methods can use separate endpoints with the same path:

```rust
use uniroute::{Endpoint, Method, Router};

fn main() -> Result<(), Box<dyn std::error::Error>> {

    let router = Router::new()
        .endpoint(
            Endpoint::path("/users")
                .method(Method::GET)
                .handler(|| async { "List users" }),
        )?
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|| async { "Create user" }),
        )?;

    // ...
}
```

Uniroute uses route templates such as `/users/{id}`. The captured value is available through `Path<T>` or the request's `param`/`match_info` accessors.

### Handler return values

Handlers are asynchronous functions. Their arguments are extracted before the function is called, and the return value must implement [`ToResponse`](https://docs.rs/uniroute/latest/uniroute/trait.ToResponse.html). You can return a response explicitly or use a built-in conversion:

```rust
use uniroute::{HttpResponse, ToResponse};

async fn text_status() -> &'static str {
    "The service is ready"
}

async fn maybe_name() -> Option<String> {
    Some("Ada".to_owned())
}

async fn create_response() -> HttpResponse {
    HttpResponse::Created()
        .content_type("text/plain; charset=utf-8")
        .body("User created")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A Result handler can return either response value:
    let success = Ok::<_, HttpResponse>(HttpResponse::Created().body("Created"));
    let failure = Err::<HttpResponse, _>(HttpResponse::BadRequest().body("Invalid input"));
    let _ = (success.to_response(), failure.to_response());

    Ok(())
}
```

`Option<T>` has special response behavior: `Some(value)` uses `value`'s response conversion and `None` becomes an empty `404 Not Found`. `Result<T, E>` does **not** automatically map `Err` to a `4xx` or `5xx` status. Both `Ok` and `Err` are converted using their own `ToResponse` implementations, so choose an error type that produces the status and body you intend.

### Composing routers

`Router::nest` adds the endpoints of another router below a prefix, and `Router::merge` adds them as they are:

```rust
use uniroute::{Endpoint, Method, RouteError, Router};

fn api() -> Result<Router, RouteError> {
    let users = Router::new().endpoint(
        Endpoint::path("/{id}")
            .method(Method::GET)
            .handler(|| async { "user" }),
    )?;

    // Serves `/api/users/{id}`.
    Router::new().nest("/api/users", users)
}
```

The other router's middleware, body limit and application data come along, and its middleware only applies to its own endpoints. Its hooks and OpenAPI configuration are dropped, since those belong to the outer router.

Libraries that receive a `&mut Router` can use `add_endpoint`, `add_endpoints`, `add_middleware` and `add_app_data`.

`GET` endpoints also answer `HEAD` requests, without the body, unless the path has a `HEAD` endpoint.

## Extractors

Declare extractors as handler arguments. Uniroute runs them before invoking the handler. Built-in extractors include:

| Extractor | Reads | Body-consuming? |
|---|---|---:|
| `Json<T>` | JSON request body | Yes |
| `Path<T>` | Parameters from the matched route | No |
| `Query<T>` | URL query string | No |
| `Headers` | Cloned request header map | No |
| `Extension<T>` | A cloned typed request extension | No |
| `Data<T>` | Shared router application data | No |
| `HttpRequest` | Shared request handle | No |
| `Method` / `Uri` | Request method or URI | No |

`Json<T>`, `Path<T>`, and `Query<T>` require `T: DeserializeOwned`. `Extension<T>` requires `T: Clone`. `Data<T>` requires `T: Send + Sync + 'static` and the matching type must have been registered with `Router::app_data`.

### A realistic endpoint

```rust
use serde::Deserialize;
use uniroute::{Endpoint, HttpResponse, Method, Router, extract::{Json, Path, Query}};

#[derive(Deserialize)]
struct UserPath {
    id: u64,
}

#[derive(Deserialize)]
struct Pagination {
    image: Option<String>,
    role: Option<String>,
}

#[derive(Deserialize)]
struct UpdateUser {
    display_name: String,
}

async fn update_user(
    Path(path): Path<UserPath>,
    Query(pagination): Query<Pagination>,
    Json(input): Json<UpdateUser>,
) -> HttpResponse {

    // Update the user...
   
    HttpResponse::Ok().json(&serde_json::json!({
        "id": path.id,
        "newDisplayName": input.display_name,
        "newPage": pagination.image,
        "newRole": pagination.role,
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users/{id}")
                .method(Method::PATCH)
                .handler(update_user),
        )?;

    // ...
}
```

For `PATCH /users/42?image=image_link&role=admin`, `Path<UserPath>` deserializes the captured `id`, `Query<Pagination>` reads the query string, and `Json<UpdateUser>` consumes and deserializes the body. **Use at most one body-consuming extractor in a handler.** Extractors in a tuple share the same mutable payload; once `Json<T>` takes the body, a later body extractor receives the replacement empty payload.

### Handling extraction failures

An extractor failure normally propagates through request handling as `UnirouteError::Extractor`. Wrap an extractor in `Result` when the handler needs to inspect the failure, or in `Option` when treating a failure as an absent value is appropriate:

```rust
use serde::Deserialize;
use uniroute::{Endpoint, HttpResponse, Method, UnirouteError, Router, extract::{Json, Path}};

#[derive(Deserialize)]
struct UserPath { id: u64 }

#[derive(Deserialize)]
struct SearchBody { term: String }

async fn search(
    path: Result<Path<UserPath>, UnirouteError>,
    body: Option<Json<SearchBody>>,
) -> HttpResponse {
    let Ok(path) = path else {
        return HttpResponse::BadRequest().body("Invalid user id");
    };

    let Some(body) = body else {
        return HttpResponse::BadRequest().body("A valid JSON search body is required");
    };

    HttpResponse::Ok().json(&serde_json::json!({
        "user_id": path.id,
        "term": body.term,
    }))
}
    
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new().endpoint(
        Endpoint::path("/users/{id}/search")
            .method(Method::POST)
            .handler(search),
    )?;

    // ...
}
```

The `Option` wrapper discards the original extraction error. The `Result` wrapper preserves it as the `Err` value; its inner error must be convertible into the chosen error type. Since a failed `Json<T>` has already taken the request payload, wrapping it in `Option` does not make the body available to another extractor.

Implement [`Extract`](https://docs.rs/uniroute/latest/uniroute/extract/trait.Extract.html) to provide an application-specific handler argument. Uniroute supports tuples of up to twelve extractors.

### Request body limit

At most 2 MiB of a request body can be read. Change this for the router, or for one endpoint:

```rust
use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, PayloadTooLarge, RouteError, Router,
    UnirouteError,
};

fn api() -> Result<Router, RouteError> {
    Router::new()
        .body_limit(64 * 1024)
        .on_error(|error: UnirouteError, _: HttpRequest| async move {
            match error.downcast_ref::<PayloadTooLarge>() {
                Some(error) => HttpResponse::PayloadTooLarge().body(error.to_string()),
                None => HttpResponse::InternalServerError().finish(),
            }
        })
        .endpoint(
            Endpoint::path("/avatar")
                .method(Method::PUT)
                .body_limit(10 * 1024 * 1024)
                .handler(|| async { "saved" }),
        )
}
```

The limit is enforced while reading, and does not affect handlers that ignore the body. Without an `on_error` hook, the response is `413 Payload Too Large`. An endpoint's limit applies once it is matched, so router middleware that reads the body is held to the router's limit.

## Application data

Use `Router::app_data` for configuration, connection pools, services, and other values shared across requests. Values must be `Send + Sync + 'static` and are stored behind shared ownership. `Data<T>` gives a handler an `Arc<T>`-backed wrapper; cloning it clones the `Arc`, not the underlying value.

```rust
use uniroute::{Endpoint, Method, Router, extract::Data};

struct AppConfig {
    service_name: String,
}

async fn service_info(config: Data<AppConfig>) -> String {
    format!("{} is running", config.service_name)
}

let config = AppConfig {
    service_name: "accounts-api".to_owned(),
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new()
        .app_data(config)
        .endpoint(
            Endpoint::path("/info")
                .method(Method::GET)
                .handler(service_info),
        )?;

    // ...
}
```

Registering another value of the same concrete type replaces the previous value. Router clones initially share configuration and application data. Builder calls use copy-on-write, so adding data or routes to one clone does not mutate another clone's configuration.

## Middleware

Middleware wraps a request and receives three owned values: `HttpRequest`, `Payload`, and `Next`. Call `next.call(request, payload).await` to continue. You can inspect or modify request extensions before continuing and inspect or modify the response afterward. Returning a response without calling `Next` short-circuits the inner pipeline.

```rust
use uniroute::{
    HttpRequest, HttpResponse, Next, Payload, Router, UnirouteError,
    header::AUTHORIZATION,
};

async fn require_api_key(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    let authorized = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        == Some("Bearer development-key");

    if !authorized {
        return Ok(HttpResponse::Unauthorized().body("Missing or invalid API key"));
    }

    next.call(request, payload).await
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new().middleware(require_api_key);

    // ...
}
```

Register middleware on `Router` to wrap the whole dispatch pipeline, including generated `404` and `405` responses. Register it on `Endpoint` to run only after that endpoint has matched. Middleware runs in registration order on the request path and in reverse order as the response returns.

Router middleware runs before matching, so path parameters are not available there. `HttpRequest::route_pattern` already is: it returns the registered pattern of the path, such as `/users/{id}`, or `None` for an unknown path.

## Request and response hooks

Hooks provide lifecycle points that are different from middleware:

- `on_request` runs after router middleware and before built-in OpenAPI route resolution and normal route matching. It can replace the request/payload or return an early response.
- `on_response` runs once for every response, after all middleware. This includes `404`, `405`, OpenAPI responses, and those of middleware, `on_request` and `on_error`.
- `on_error` converts errors propagated by router or endpoint middleware, extractors, or OpenAPI document generation into a response. `UnirouteError::status` suggests one, such as `400` for invalid JSON. Without this hook, errors of the client are answered with that status, and all others with `500`. The `on_request` and `on_response` hooks return outcomes directly, and a handler's `Result` is converted through `ToResponse`; neither is itself sent to `on_error` as a pipeline error. The error handler returns a response directly, so it cannot recursively handle its own failure.

```rust
use serde_json::json;
use uniroute::{
    HttpResponse, OnRequest, Router,
    header::{HeaderName, HeaderValue},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new()
        .on_request(|request, payload| async move {
            if request.path() == "/maintenance" {
                OnRequest::response(HttpResponse::ServiceUnavailable().body("Maintenance"))
            } else {
                OnRequest::Request { request, payload }
            }
        })
        .on_response(|mut response, _request| async move {
            response.headers_mut().insert(
                HeaderName::from_static("x-api-layer"),
                HeaderValue::from_static("uniroute"),
            );
            response
        })
        .on_error(|error, request| async move {
            HttpResponse::build(error.status()).json(&json!({
                "error": error.to_string(),
                "path": request.path(),
            }))
        });

    // ...
}
```

Registering another hook of the same kind replaces the previous hook. Router-level middleware wraps the responses of `on_request`, but not those of `on_error` and `on_response`.

## OpenAPI

Uniroute can generate an OpenAPI document from three sources:

1. Metadata attached directly to an `Endpoint` with `open_api`.
2. Operations and schemas generated by Utoipa's `#[utoipa::path]` macro and attached with `handler_with_utoipa`.
3. A complete Utoipa document imported with `Router::openapi_document`.

These sources are merged when `Router::openapi` generates the document. Duplicate path/method operations, operation IDs, conflicting components, duplicate parameters or response statuses, and undocumented route path parameters are reported as `OpenApiError`.

### Manual metadata

Use manual metadata when you want Uniroute to describe the operation without adding a procedural-macro annotation to a handler. The handler below still uses the normal `Json` extractor and returns a JSON response; the metadata documents that behavior but does not enforce it at runtime:

```rust
use serde::Deserialize;
use uniroute::{
    Content, Endpoint, HttpResponse, Method, OpenApiConfig, OpenApiMetadata,
    RequestBody, Response as ApiResponse, Router, StatusCode,
    extract::Json,
};

#[derive(Deserialize)]
struct CreateUser {
    name: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let metadata = OpenApiMetadata {
        operation_id: Some("createUser".into()),
        summary: Some("Create a user".into()),
        description: Some("Creates a user record from the submitted JSON body.".into()),
        tags: vec!["Users".into()],
        request_body: Some(RequestBody {
            description: Some("User details to create".into()),
            required: true,
            content: vec![Content {
                content_type: "application/json".into(),
                schema: None,
            }],
        }),
        responses: vec![ApiResponse {
            status: StatusCode::CREATED,
            description: "The user was created".into(),
            content: vec![Content {
                content_type: "application/json".into(),
                schema: None,
            }],
        }],
        ..OpenApiMetadata::default()
    };

    let router = Router::new()
        .openapi_config(OpenApiConfig::new("Accounts API", "1.0.0"))
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|Json(input): Json<CreateUser>| async move {
                    HttpResponse::Created().json(&serde_json::json!({
                        "id": 1,
                        "name": input.name,
                    }))
                })
                .open_api(metadata),
        )?;

    let document = router.openapi("Accounts API", "1.0.0")?;

    // ...
}
```

For a path such as `/users/{id}`, include a documented `Parameter` with `ParameterIn::Path` and the same parameter name. Uniroute validates that each route template parameter is represented in the OpenAPI operation. A catch-all parameter such as `{*path}` is documented as `path`. `Content::schema` is optional; when you need reusable or fully described schemas, use Utoipa types or macro integration.

### Utoipa path operations

Use Utoipa's `#[utoipa::path]` macro to generate operation metadata and schema references. Because Utoipa generates its `Path` and `SchemaReferences` implementations on a marker type, declare a marker with `impl_for` and pass that type to `Endpoint::handler_with_utoipa`.

The endpoint path and allowed HTTP methods are derived from the generated Utoipa metadata. You do not need to repeat them when registering the endpoint.

```rust
use serde::Deserialize;
use utoipa::ToSchema;
use uniroute::{Endpoint, HttpResponse, Router, extract::Json};

struct CreateUserOperation;

#[derive(Deserialize, ToSchema)]
struct CreateUser {
    name: String,
}

#[derive(ToSchema)]
struct User {
    id: u64,
    name: String,
}

#[utoipa::path(
    post,
    path = "/users",
    request_body = CreateUser,
    responses(
        (status = 201, description = "User created", body = User)
    ),
    impl_for = CreateUserOperation
)]
async fn create_user(Json(input): Json<CreateUser>) -> HttpResponse {
    HttpResponse::Created().json(&serde_json::json!({
        "id": 1,
        "name": input.name,
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new().endpoint(
        Endpoint::handler_with_utoipa::<CreateUserOperation, _, _, _>(create_user),
    )?;

    // ...
}
```

The marker type is used only to associate the generated Utoipa metadata with the operation. It does not need to be instantiated. Referenced schemas are collected and added to the generated document's components.

You can still configure endpoint-specific middleware after creating the endpoint:

```rust
let endpoint =
    Endpoint::handler_with_utoipa::<CreateUserOperation, _, _, _>(create_user)
        .middleware(authenticate);
```

### Document and reference routes

`Router::new()` starts with the built-in routes enabled:

| Route | Purpose |
|---|---|
| `GET /api/openapi.json` | Generated OpenAPI JSON document |
| `GET /api/reference` | Scalar page that loads the JSON document |

Customize the paths and the metadata used by the built-in documentation routes with `OpenApiConfig`. The configuration title and API version are used when those routes generate the document. When calling `Router::openapi` directly, its `title` and `version` arguments initialize a new document; an imported document retains its own `info` section:

```rust
use uniroute::{OpenApiConfig, Router};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let router = Router::new().openapi_config(
        OpenApiConfig::new("Accounts API", "1.0.0")
            .reference_path("/docs")
            .json_path("/docs/openapi.json"),
    );

    // ...
}
```

The document is generated once and then cached. The reference page loads a fixed version of Scalar from jsDelivr and verifies its hash. To host the script yourself, pass its URL to `Router::openapi_script`.

## Testing

The `uniroute::test` module sends requests through a `Router` without starting a server or an adapter.

```rust
use uniroute::test::{
    TestRequest,
    call_service,
    read_body,
    read_body_json,
    call_and_read_body,
    call_and_read_body_json,
};
```

`call_service(&router, request)` builds the `HttpRequest` and `Payload`, attaches the application data configured on the router, and passes the request to `Router::handle`. This is the same entry point the adapters use, so router middleware, hooks, route matching, path parameters, endpoint middleware, extractors, handlers, response conversion, and error handling all run as they do in production.

It returns `Result<HttpResponse, UnirouteError>`. An error is returned when the request could not be built, or when processing fails and the router has no `on_error` handler.

### Building requests

`TestRequest` provides `get()`, `post()`, `put()`, `patch()`, `delete()`, and `method()` for other methods. Use `uri()` for the path and query string, `insert_header()` to set a header, `append_header()` to add another value, and `extension()` to insert a request extension. Invalid headers or URIs are reported as an error by `call_service`.

```rust
let get = TestRequest::get().uri("/users/42?verbose=true");

let post = TestRequest::post()
    .uri("/users")
    .insert_header(("x-request-id", "abc"))
    .set_json(serde_json::json!({ "name": "Ada" }));
```

`set_json()` serializes a value and sets `Content-Type: application/json`. `set_payload()` sets the raw body.

There is no `app_data()` on `TestRequest`: application data always comes from the router.

### Application data and router middleware

Values registered with `Router::app_data` are available to handlers and middleware called through `call_service`; do not register them again on the request. Router middleware runs before the handler, so a handler that extracts a value inserted by middleware can be tested directly.

```rust
use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, Next, Payload, Router, StatusCode,
    UnirouteError,
    extract::{Data, Extension},
    test::{TestRequest, call_service},
};

struct Greeting(String);

#[derive(Clone)]
struct CurrentUser(String);

async fn authenticate(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    let Some(user) = request
        .headers()
        .get("x-user")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
    else {
        return Ok(HttpResponse::Unauthorized().finish());
    };

    request.extensions_mut().insert(CurrentUser(user));

    next.call(request, payload).await
}

async fn greet(greeting: Data<Greeting>, user: Extension<CurrentUser>) -> String {
    format!("{}, {}!", greeting.0, user.0.0)
}

fn app() -> Router {
    Router::new()
        .app_data(Greeting("Hello".to_owned()))
        .middleware(authenticate)
        .endpoint(Endpoint::path("/greet").method(Method::GET).handler(greet))
        .unwrap()
}

#[tokio::test]
async fn greets_the_authenticated_user() {
    let response = call_service(
        &app(),
        TestRequest::get()
            .uri("/greet")
            .insert_header(("x-user", "Ada")),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn rejects_requests_without_a_user() {
    let response = call_service(&app(), TestRequest::get().uri("/greet"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
```

### Reading response bodies

Use `call_service` when you need to inspect response metadata such as the status or headers. Use `read_body` or `read_body_json` to consume the response body.

```rust
let response = call_service(&app, TestRequest::get().uri("/users/42"))
    .await
    .unwrap();

assert_eq!(response.status(), StatusCode::OK);

let body = read_body(response).await.unwrap();
```

For JSON responses, `read_body_json` collects the body and deserializes it into a `serde_json::Value`:

```rust
let response = call_service(&app, TestRequest::get().uri("/users/42"))
    .await
    .unwrap();

let body = read_body_json(response).await.unwrap();

assert_eq!(body["id"], 42);
```

If you only need the response body and do not need to inspect its status or headers, use `call_and_read_body` or `call_and_read_body_json`. These combine the request and body-reading steps:

```rust
let body = call_and_read_body(
    &app,
    TestRequest::get().uri("/users/42"),
)
.await
.unwrap();

let json = call_and_read_body_json(
    &app,
    TestRequest::get().uri("/users/42"),
)
.await
.unwrap();

assert_eq!(json["id"], 42);
```

The body-reading helpers consume the response. If you need to assert both response metadata and its body, inspect the metadata before passing the response to `read_body` or `read_body_json`.

The test runtime (here `tokio`, with its `macros` and `rt` features) is your own dev-dependency. Uniroute provides the request and response-body testing helpers, but does not provide a test runtime.

## Server adapters

An adapter translates the host framework's request and response types to and from Uniroute's common types. It does not start a separate Uniroute worker pool. The framework remains responsible for listening, server configuration, and its own runtime.

| Adapter | Feature | Integration point | Request-body behavior |
|---|---|---|---|
| Actix Web 4 | `actix` | `App::default_service` | Reads the Actix payload as the handler reads the body |
| Axum 0.8 | `axum` | `Router::fallback` plus `axum_adapter::serve` | Passes the Axum body stream through to Uniroute |
| Rocket 0.5 | `rocket` | Low-priority catch-all routes via `rocket_adapter::serve` | Buffers the request body up to Rocket's `limits.bytes` setting, which is 8 KiB by default |

Every adapter describes the connection, which `HttpRequest::connection_info()` returns: the scheme, the address that the server listens on, and the peer address. Behind a reverse proxy, these describe the connection to the proxy. Uniroute never reads `Forwarded` or `X-Forwarded-*` headers, because only the application knows whether to trust them.

### Actix Web

Store the Uniroute router in `web::Data` and register the adapter as the default service. Native Actix routes are matched first; requests reaching the default service are passed to Uniroute.

```rust
use actix_web::{web, App, HttpServer};
use uniroute::{adapters::actix_adapter, Endpoint, Method, Router};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let api = Router::new()
        .endpoint(
            Endpoint::path("/api/health")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .expect("valid API routes");

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(api.clone()))
            .default_service(web::to(actix_adapter::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

Errors while reading the body reach `on_error`. The [body limit](#request-body-limit) applies as the body is read.

### Axum

Use the adapter handler as the Axum fallback and pass both the Axum application and Uniroute router to `serve`. Native Axum routes retain precedence over the fallback.

```rust
use axum::{routing::get, Router as AxumRouter};
use tokio::net::TcpListener;
use uniroute::{adapters::axum_adapter, Endpoint, Method, Router};

async fn native_health() -> &'static str {
    "served by Axum"
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let api = Router::new()
        .endpoint(
            Endpoint::path("/api/users")
                .method(Method::GET)
                .handler(|| async { "served by Uniroute" }),
        )
        .expect("valid API routes");

    let app = AxumRouter::new()
        .route("/native/health", get(native_health))
        .fallback(axum_adapter::handler);

    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    axum_adapter::serve(listener, app, api).await
}
```

The adapter adds the Uniroute router as an Axum `Extension`, and provides the peer address. If you start the server yourself, for example to use TLS, use `into_make_service_with_connect_info`, or else `HttpRequest::peer_addr()` returns `None`:

```rust
use std::net::SocketAddr;

use axum::{Extension, Router as AxumRouter};
use tokio::net::TcpListener;
use uniroute::Router;

async fn serve(listener: TcpListener, app: AxumRouter, api: Router) -> std::io::Result<()> {
    let service = app
        .layer(Extension(api))
        .into_make_service_with_connect_info::<SocketAddr>();

    axum::serve(listener, service).await
}
```

### Rocket

`rocket_adapter::serve` mounts low-priority catch-all routes and launches Rocket. Native Rocket routes keep precedence. The fallback currently registers `GET`, `POST`, `PUT`, `DELETE`, `PATCH`, `HEAD`, `OPTIONS`, `TRACE`, and `CONNECT` routes.

```rust
#[rocket::get("/native/health")]
fn native_health() -> &'static str {
    "served by Rocket"
}

#[rocket::main]
async fn main() -> Result<(), rocket::Error> {
    use uniroute::{adapters::rocket_adapter, Endpoint, Method, Router};

    let api = Router::new()
        .endpoint(
            Endpoint::path("/api/health")
                .method(Method::GET)
                .handler(|| async { "served by Uniroute" }),
        )
        .expect("valid API routes");

    let rocket = rocket::build().mount("/", rocket::routes![native_health]);
    rocket_adapter::serve(rocket, api).await?;
    Ok(())
}
```

Rocket's request version is represented as HTTP/1.1 by this adapter. Request bodies are read using Rocket's configured `limits.bytes` limit; reading a larger body fails like it does for the [body limit](#request-body-limit). When converting responses, hop-by-hop headers, `Content-Length` (because the body is streamed), and header values that are not valid UTF-8 are omitted. The response body is streamed; an error in it aborts the response, since the status has already been sent. This needs Rocket 0.5.4 or newer.

### Combining adapters

You can compile more than one adapter feature into the same application or library. Use one router definition and choose the adapter in each host application. The adapters are integration points, not a way to run several HTTP servers from one `Router` automatically.

## Examples

The [`examples/`](examples/) directory contains runnable host-framework and OpenAPI examples:

- [`actix-web`](examples/actix-web): Actix default-service integration.
- [`axum`](examples/axum): Axum fallback integration alongside native routes.
- [`rocket`](examples/rocket): Rocket fallback integration alongside native routes.
- [`openapi-manual`](examples/openapi-manual): manually defined operation metadata.
- [`openapi-macros`](examples/openapi-macros): Utoipa-generated operation and schemas.

## Performance

The following benchmarks were run through GitHub Actions against the current implementation. They compare native framework handlers with equivalent handlers running through Uniroute's adapters, and measure the cost of the router independently of a server.

Run `cargo bench` to reproduce the benchmarks locally. Results depend on the machine and environment used for testing and should not be treated as universal performance guarantees.

### Router overhead

Measures the cost of routing requests through Uniroute without starting a server. The benchmark uses a router with 28 endpoints, two router-level middlewares, one endpoint middleware, and OpenAPI metadata on most endpoints.

| Benchmark | Time |
|---|---:|
| Static route | 926.92 ns |
| Parameterized route | 1.0434 µs |
| Not found | 607.80 ns |
| OpenAPI JSON | 676.13 ns |

These measurements isolate the router itself from network, server, and adapter overhead.

### Adapter overhead

Measures end-to-end request latency when routing a request through each framework natively or through its Uniroute adapter. Additional latency is the difference between the two measurements.

| Framework | Native | Uniroute | Additional latency | Relative overhead |
|---|---:|---:|---:|---:|
| Actix Web | 51.04 µs | 73.73 µs | 22.69 µs | +44.5% |
| Axum | 49.68 µs | 51.19 µs | 1.51 µs | +3.0% |
| Rocket | 53.93 µs | 88.38 µs | 34.45 µs | +63.9% |

### JSON response overhead

Measures request handling when the endpoint returns a JSON response, comparing each framework's native implementation against its Uniroute adapter.

| Framework | Native | Uniroute | Additional latency | Relative overhead |
|---|---:|---:|---:|---:|
| Actix Web | 48.99 µs | 71.21 µs | 22.22 µs | +45.4% |
| Axum | 49.22 µs | 48.98 µs | −0.24 µs | −0.5% |
| Rocket | 50.49 µs | 84.62 µs | 34.13 µs | +67.6% |

For Axum, the measured Uniroute result is marginally faster than the native result. Differences this small should be treated as measurement variation rather than a meaningful performance advantage.

### Concurrent throughput

The concurrent benchmarks measure throughput at different request counts. Values are in thousands of requests per second (`k req/s`). Each comparison shows **Native / Uniroute (relative throughput reduction)**.

The following JSON response concurrency results were available:

| Framework | 1 request | 10 requests | 100 requests | 500 requests |
|---|---:|---:|---:|---:|
| Axum | — / 19.05 | — / 65.79 | — / 93.35 | 93.00 / 86.17 (−7.3%) |
| Rocket | 18.13 / 11.23 (−38.1%) | 57.82 / 39.12 (−32.4%) | 78.48 / 54.82 (−30.1%) | 63.33 / 52.51 (−17.1%) |

Native Axum results were available only for 500 concurrent requests in the supplied results. Actix Web concurrency results and the regular-request concurrency results are not included here.

All benchmark results are specific to the machine and environment used for testing. They are useful for comparing implementations under the same conditions, but should not be treated as universal performance guarantees.

## License

Uniroute is distributed under the MIT license.
