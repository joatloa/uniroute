---
title: Axum
description: Run a Uniroute router inside Axum 0.8.
icon: server
---

Use the adapter as the fallback, and start the server with `axum_adapter::serve`:

```rust,no_run
use axum::routing::get;
use tokio::net::TcpListener;
use uniroute::{Endpoint, Method, Router, adapters::axum_adapter};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let api = Router::new()
        .endpoint(
            Endpoint::path("/api/health")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .expect("the routes are valid");

    let app = axum::Router::new()
        .route("/native", get(|| async { "from Axum" }))
        .fallback(axum_adapter::handler);

    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    axum_adapter::serve(listener, app, api).await
}
```

Axum tries its own routes first. What it doesn't know goes to Uniroute.

## Start the server yourself

If you need this, for example for TLS, add the router as an `Extension`, and pass on the address of the client:

```rust
use std::net::SocketAddr;

use axum::Extension;
use tokio::net::TcpListener;
use uniroute::Router;

async fn serve(listener: TcpListener, app: axum::Router, api: Router) -> std::io::Result<()> {
    let service = app
        .layer(Extension(api))
        .into_make_service_with_connect_info::<SocketAddr>();

    axum::serve(listener, service).await
}
```

<Callout type="warning">
With a plain `axum::serve(listener, app)`, `peer_addr()` is always `None`. Anything that needs the client's address, such as rate limits, then can't tell clients apart.
</Callout>

Needs the feature `axum`. See [`examples/axum`](https://github.com/joatloa/uniroute/tree/main/examples/axum).
