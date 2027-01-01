---
title: Reading requests
description: Get JSON, path, query and headers as arguments of your handler.
icon: braces
---

Say what your handler needs, and Uniroute reads it from the request:

```rust
use serde::Deserialize;
use serde_json::json;
use uniroute::{
    Endpoint, HttpResponse, Method, RouteError, Router,
    extract::{Json, Path, Query},
};

#[derive(Deserialize)]
struct Options {
    notify: Option<bool>,
}

#[derive(Deserialize)]
struct UpdateUser {
    name: String,
}

async fn update_user(
    id: Path<u64>,
    options: Query<Options>,
    body: Json<UpdateUser>,
) -> HttpResponse {
    HttpResponse::Ok().json(json!({
        "id": *id,
        "name": body.name,
        "notified": options.notify.unwrap_or(false),
    }))
}

fn api() -> Result<Router, RouteError> {
    Router::new().endpoint(
        Endpoint::path("/users/{id}")
            .method(Method::PATCH)
            .handler(update_user),
    )
}
```

For `PATCH /users/42?notify=true` with the body `{"name": "Ada"}`, all three are filled in. If one can't be read, your handler doesn't run, and the client receives `400 Bad Request`.

## What you can ask for

| Argument | Gives you |
|---|---|
| `Json<T>` | The body |
| `Path<T>` | The parameters of the path |
| `Query<T>` | What follows the `?` |
| `Headers` | All headers |
| `Data<T>` | [Shared data](./shared-data.md) of the router |
| `Extension<T>` | Something that [middleware](./middleware.md#pass-something-to-the-handler) left for you |
| `HttpRequest` | [The whole request](../reference/request.md), without the body |
| `Method`, `Uri` | Just that |

A handler can have up to twelve.

<Callout type="warning" title="Read the body once">
Use only one argument that reads the body, such as `Json`. A second one finds it empty.
</Callout>

## Path

For one parameter, use its type: `Path<u64>`. For several, use a struct whose fields have the names of the parameters, or a tuple in the same order.

## Handle bad input yourself

Wrap an argument, and your handler runs even if it can't be read:

```rust
use serde::Deserialize;
use uniroute::{HttpResponse, UnirouteError, extract::{Json, Query}};

#[derive(Deserialize)]
struct Search {
    term: String,
}

async fn search(
    page: Option<Query<u32>>,
    body: Result<Json<Search>, UnirouteError>,
) -> HttpResponse {
    match body {
        Ok(search) => HttpResponse::Ok().body(format!("{}, {}", search.term, page.is_some())),
        Err(error) => HttpResponse::BadRequest().body(error.to_string()),
    }
}
```

`Option` tells you that it failed, and `Result` also tells you why. To change the answer for all handlers at once, use [`on_error`](./errors.md).

## Size of the body

A body can have up to 2 MiB. Anything larger gives `413 Payload Too Large`. Change it for the whole router, or for one endpoint:

```rust
use uniroute::{Endpoint, Method, RouteError, Router};

fn api() -> Result<Router, RouteError> {
    Router::new().body_limit(64 * 1024).endpoint(
        Endpoint::path("/avatar")
            .method(Method::PUT)
            .body_limit(10 * 1024 * 1024)
            .handler(|| async { "saved" }),
    )
}
```

Router middleware runs before the endpoint is known, so the router's limit applies there.

## Write your own

Implement `Extract` for anything that several handlers need. This one reads a header:

```rust
use std::future::{Ready, ready};
use uniroute::{HttpRequest, UnirouteError, extract::Extract, types::Payload};

struct Language(String);

impl Extract for Language {
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(request: &HttpRequest, _body: &mut Payload) -> Self::Future {
        let language = request
            .headers()
            .get("accept-language")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en");
        ready(Ok(Self(language.to_owned())))
    }
}

async fn greet(language: Language) -> &'static str {
    if language.0.starts_with("de") { "Hallo!" } else { "Hello!" }
}
```
