---
title: Describe endpoints by hand
label: By hand
description: Add a summary, a body and responses to an endpoint.
icon: pencil
---

```rust
use uniroute::{
    Content, Endpoint, Method, OpenApiMetadata, RequestBody, Response, RouteError, Router,
    StatusCode,
};

fn json() -> Vec<Content> {
    vec![Content { content_type: "application/json".into(), schema: None }]
}

fn api() -> Result<Router, RouteError> {
    let description = OpenApiMetadata {
        operation_id: Some("createUser".into()),
        summary: Some("Create a user".into()),
        tags: vec!["Users".into()],
        request_body: Some(RequestBody {
            description: Some("The new user".into()),
            required: true,
            content: json(),
        }),
        responses: vec![Response {
            status: StatusCode::CREATED,
            description: "The user was created".into(),
            content: json(),
        }],
        ..OpenApiMetadata::default()
    };

    Router::new().endpoint(
        Endpoint::path("/users")
            .method(Method::POST)
            .handler(|| async { "created" })
            .open_api(description),
    )
}
```

- **It is only a description.** It doesn't check requests. Your handler's arguments do.
- **Describe every path parameter.** For `/users/{id}`, add a parameter `id` of the kind `ParameterIn::Path`. For `{*path}`, its name is `path`.
- **`schema`** describes the form of the JSON. If you need that, [Utoipa](./utoipa.md) is less work.

A full example is in [`examples/openapi-manual`](https://github.com/joatloa/uniroute/tree/main/examples/openapi-manual).
