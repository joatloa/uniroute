---
title: Routing
description: Connect paths and methods to handlers, and combine routers.
icon: route
---

An endpoint needs a path, at least one method, and a handler:

```rust
use uniroute::{Endpoint, Method, RouteError, Router};

fn api() -> Result<Router, RouteError> {
    Router::new()
        .endpoint(
            Endpoint::path("/users")
                .method(Method::GET)
                .handler(|| async { "all users" }),
        )?
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|| async { "a new user" }),
        )
}
```

One path can have a different handler for each method. To use one handler for several, call `.methods([Method::PUT, Method::PATCH])`.

## Paths with parameters

| Path | Matches | Parameter |
|---|---|---|
| `/users` | `/users` | - |
| `/users/{id}` | `/users/42` | `id` is `42` |
| `/files/{*path}` | `/files/a/b.txt` | `path` is `a/b.txt` |

[`Path`](./reading-requests.md#path) hands the parameters to your handler.

## Combine routers

Split a large API into routers, and put them together. `nest` adds a prefix, and `merge` doesn't:

```rust
use uniroute::{Endpoint, Method, RouteError, Router};

fn users() -> Result<Router, RouteError> {
    Router::new().endpoint(
        Endpoint::path("/{id}")
            .method(Method::GET)
            .handler(|| async { "one user" }),
    )
}

/// Answers `/api/users/{id}`.
fn api() -> Result<Router, RouteError> {
    Router::new().nest("/api/users", users()?)
}
```

| Comes along | Stays behind |
|---|---|
| Endpoints, middleware, body limit, shared data | Hooks, settings of the API documentation |

The middleware of the inner router only runs for its own endpoints.

## Add to a router of somebody else

A library can receive a `&mut Router` and add to it with `add_endpoint`, `add_endpoints`, `add_middleware` and `add_app_data`.

## Good to know

- **Mistakes are found at the start.** `endpoint` returns a `RouteError` if a path is invalid, a method is registered twice, or there is no method or handler.
- **`HEAD` works by itself** wherever there is a `GET`. It sends the same answer without the body.
- **`405` answers** list the methods that would work in the `Allow` header.
