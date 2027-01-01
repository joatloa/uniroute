---
title: Testing
description: Send requests to your router without starting a server.
icon: flask-conical
---

The module `uniroute::test` runs a request through the whole router, with middleware, hooks and arguments, just like a server would:

```rust
use uniroute::{
    Endpoint, Method, Router, StatusCode,
    extract::Path,
    test::{TestRequest, call_service, read_body},
};

fn api() -> Router {
    Router::new()
        .endpoint(
            Endpoint::path("/hello/{name}")
                .method(Method::GET)
                .handler(|name: Path<String>| async move { format!("Hello, {}!", *name) }),
        )
        .unwrap()
}

#[tokio::test]
async fn greets_by_name() {
    let request = TestRequest::get().uri("/hello/Ada");
    let response = call_service(&api(), request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(read_body(response).await.unwrap(), "Hello, Ada!");
}
```

Add a runtime for the tests:

```toml title="Cargo.toml"
[dev-dependencies]
tokio = { version = "1", features = ["macros", "rt"] }
```

## Build a request

```rust
use serde_json::json;
use uniroute::test::TestRequest;

let request = TestRequest::post()
    .uri("/users?notify=true")
    .insert_header(("x-request-id", "abc"))
    .set_json(json!({ "name": "Ada" }));
```

| Method | Sets |
|---|---|
| `get()`, `post()`, `put()`, `patch()`, `delete()` | The method. Use `.method(...)` for others |
| `uri` | The path and the query |
| `insert_header`, `append_header` | A header |
| `set_json` | A JSON body, and its content type |
| `set_payload` | Any other body |
| `extension` | What middleware would have left |
| `peer_addr` | The address of the client |

Shared data comes from the router, so there is nothing to set.

## Read the response

| Function | Gives you |
|---|---|
| `call_service` | The response, to look at the status and headers |
| `read_body`, `read_body_json` | The body of a response |
| `call_and_read_body`, `call_and_read_body_json` | The body in one step |

Reading the body uses up the response, so look at the status first.
