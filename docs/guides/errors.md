---
title: Errors
description: What happens if a request fails, and how to answer in your own format.
icon: circle-alert
---

Without any code of yours, clients receive a fitting status and no body:

| What went wrong | Status |
|---|---|
| An argument can't be read, such as invalid JSON | `400 Bad Request` |
| The body is too large | `413 Payload Too Large` |
| Shared data is missing, or middleware failed | `500 Internal Server Error` |

## Your own format

`on_error` turns every such error into a response:

```rust
use serde_json::json;
use uniroute::{HttpResponse, Router};

let router = Router::new().on_error(|error, request| async move {
    let status = error.status();
    if status.is_server_error() {
        // For you, and not for the client.
        eprintln!("{} failed: {error}", request.path());
        return HttpResponse::build(status).json(json!({ "error": "Something went wrong" }));
    }
    HttpResponse::build(status).json(json!({ "error": error.to_string() }))
});
```

`error.status()` is the status from the table above.

## Find out what it was

`downcast_ref` looks for a certain error inside:

```rust
use uniroute::{HttpResponse, PayloadTooLarge, Router};

let router = Router::new().on_error(|error, _request| async move {
    match error.downcast_ref::<PayloadTooLarge>() {
        Some(error) => HttpResponse::PayloadTooLarge()
            .body(format!("Send at most {} bytes", error.limit())),
        None => HttpResponse::build(error.status()).finish(),
    }
});
```

## What doesn't arrive there

- **An `Err` from your handler** is a [response of its own](./responses.md#return-your-own-errors).
- **`404` and `405`** are ordinary responses. Change them in `on_response`.
