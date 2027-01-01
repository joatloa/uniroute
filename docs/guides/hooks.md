---
title: Hooks
description: Three fixed points where you can step in for every request.
icon: webhook
---

A router can have one hook of each kind. Setting another replaces it.

| Hook | Runs | Typical use |
|---|---|---|
| `on_request` | After router middleware, before the route is looked up | Maintenance mode |
| `on_response` | At the very end, for every response | Headers that are always there |
| `on_error` | When something failed | [The same form for every error](./errors.md) |

```rust
use uniroute::{HttpResponse, OnRequest, Router, header::HeaderValue};

let router = Router::new()
    .on_request(|request, payload| async move {
        if request.path() == "/old" {
            // Answer at once.
            OnRequest::response(HttpResponse::Gone().body("This page is gone"))
        } else {
            // Go on.
            OnRequest::Request { request, payload }
        }
    })
    .on_response(|mut response, _request| async move {
        response
            .headers_mut()
            .insert("x-content-type-options", HeaderValue::from_static("nosniff"));
        response
    });
```

`on_response` sees everything that is sent: answers of handlers and middleware, `404`, `405`, and the responses of the other hooks.

## Hook or middleware?

Use **middleware** to do something before and after, to apply it to one endpoint, or to have several. Use a **hook** for something that must hold for every response without exception.
