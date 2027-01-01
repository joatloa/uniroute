---
title: Actix Web
description: Run a Uniroute router inside Actix Web 4.
icon: server
---

Store the router in `web::Data`, and use the adapter as the default service:

```rust,no_run
use actix_web::{App, HttpServer, web};
use uniroute::{Endpoint, Method, Router, adapters::actix_adapter};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let api = Router::new()
        .endpoint(
            Endpoint::path("/api/health")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .expect("the routes are valid");
    let api = web::Data::new(api);

    HttpServer::new(move || {
        App::new()
            .app_data(api.clone())
            .route("/native", web::get().to(|| async { "from Actix Web" }))
            .default_service(web::to(actix_adapter::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

Actix Web tries its own routes first. What it doesn't know goes to Uniroute.

The body is read while your handler asks for it, so the [size limit](../guides/reading-requests.md#size-of-the-body) stops a body that is too large early.

Needs the feature `actix`. See [`examples/actix-web`](https://github.com/joatloa/uniroute/tree/main/examples/actix-web).
