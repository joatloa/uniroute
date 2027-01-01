---
title: Middleware
description: Run code before and after handlers, for example to check who is asking.
icon: layers
---

Middleware receives the request, and `next`, which is everything that comes after it:

```rust
use uniroute::{
    HttpRequest, HttpResponse, Next, Payload, Router, UnirouteError,
    header::AUTHORIZATION,
};

async fn require_key(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    let key = request.headers().get(AUTHORIZATION);
    if key.is_none_or(|key| key != "Bearer example-key") {
        // Stop here. The handler doesn't run.
        return Ok(HttpResponse::Unauthorized().body("The API key is missing or wrong"));
    }

    // Go on, and wait for the response.
    let response = next.call(request, payload).await?;
    println!("{}", response.status());
    Ok(response)
}

let router = Router::new().middleware(require_key);
```

- Code **before** `next.call` runs on the way to the handler.
- Code **after** it runs on the way back, and can change the response.
- **Without** calling it, you answer the request yourself.

## Everywhere, or for one endpoint

| On | Runs for |
|---|---|
| `Router::middleware` | Every request, including those that end in `404` or `405` |
| `Endpoint::middleware` | Requests to this endpoint |

The first one that you add runs first, and sees the response last.

Router middleware runs before the route is looked up, so it can't read path parameters. `request.route_pattern()` already works: it returns the pattern, such as `/users/{id}`, which is handy for statistics.

## Pass something to the handler

Put it into the request's extensions. The handler takes it out with `Extension`:

```rust
use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, Next, Payload, RouteError, Router,
    UnirouteError, extract::Extension,
};

#[derive(Clone)]
struct CurrentUser {
    name: String,
}

async fn sign_in(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    // Look up the user here.
    let user = CurrentUser { name: "Ada".to_owned() };
    request.extensions_mut().insert(user);

    next.call(request, payload).await
}

async fn profile(user: Extension<CurrentUser>) -> String {
    format!("Hello, {}!", user.name)
}

fn api() -> Result<Router, RouteError> {
    Router::new().endpoint(
        Endpoint::path("/profile")
            .method(Method::GET)
            .handler(profile)
            .middleware(sign_in),
    )
}
```
