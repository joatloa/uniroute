---
title: Rocket
description: Run a Uniroute router inside Rocket 0.5.
icon: server
---

Pass your Rocket and the router to `rocket_adapter::serve`:

```rust,no_run
use uniroute::{Endpoint, Method, Router, adapters::rocket_adapter};

#[rocket::get("/native")]
fn native() -> &'static str {
    "from Rocket"
}

#[rocket::main]
async fn main() -> Result<(), rocket::Error> {
    let api = Router::new()
        .endpoint(
            Endpoint::path("/api/health")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .expect("the routes are valid");

    let rocket = rocket::build().mount("/", rocket::routes![native]);
    rocket_adapter::serve(rocket, api).await?;
    Ok(())
}
```

Rocket tries its own routes first. What it doesn't know goes to Uniroute.

## Good to know

- **Bodies are limited to 8 KiB by default.** That is Rocket's own limit, and it applies besides [Uniroute's](../guides/reading-requests.md#size-of-the-body). Raise `limits.bytes` in the settings of Rocket.
- **The whole body is read first,** before your handler runs.
- **The HTTP version** is always reported as 1.1.
- **Some headers are left out** of responses: those about the connection, `Content-Length`, and values that aren't valid UTF-8.
- **Rocket 0.5.4 or newer** is needed.

Needs the feature `rocket`. See [`examples/rocket`](https://github.com/joatloa/uniroute/tree/main/examples/rocket).
