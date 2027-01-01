---
title: Describe endpoints with Utoipa
label: With Utoipa
description: Let a macro describe the endpoint and its types.
icon: wand
---

[Utoipa](https://docs.rs/utoipa) has a macro that describes a handler. Add it to your project:

```toml title="Cargo.toml"
utoipa = "6"
```

```rust
use serde::Deserialize;
use uniroute::{Endpoint, HttpResponse, RouteError, Router, extract::Json};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
struct CreateUser {
    name: String,
}

/// Only a name for the description. It is never created.
struct CreateUserOperation;

#[utoipa::path(
    post,
    path = "/users",
    request_body = CreateUser,
    responses((status = 201, description = "The user was created")),
    impl_for = CreateUserOperation
)]
async fn create_user(user: Json<CreateUser>) -> HttpResponse {
    HttpResponse::Created().body(format!("Created {}", user.name))
}

fn api() -> Result<Router, RouteError> {
    Router::new().endpoint(
        Endpoint::handler_with_utoipa::<CreateUserOperation, _, _, _>(create_user),
    )
}
```

**Don't repeat the path and the method.** Uniroute takes them from the macro. Types with `ToSchema` are added to the document by themselves.

Everything else works as usual, such as `.middleware(...)` after `handler_with_utoipa`.

A full example is in [`examples/openapi-macros`](https://github.com/joatloa/uniroute/tree/main/examples/openapi-macros).
