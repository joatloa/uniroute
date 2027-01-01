# Uniroute

**Write an HTTP API once, and run it on Actix Web, Axum or Rocket.**

**[Read the documentation](https://joatloa.github.io/uniroute/)**

Uniroute is for libraries with HTTP endpoints, and for APIs that have to run on more than one server framework. It is not a web server: your framework keeps accepting the connections.

## Features

- **Routing** by path and method, with parameters, nesting and merging.
- **Typed requests:** JSON, path, query, headers and shared data as arguments of your handler.
- **Simple responses:** return text, bytes, `HttpResponse`, `Option` or `Result`.
- **Middleware** for the whole router or one endpoint, and hooks for requests, responses and errors.
- **OpenAPI** document and reference page, described by hand or with Utoipa.
- **Testing** without a server.
- **Adapters** for Actix Web 4, Axum 0.8 and Rocket 0.5.4.

## Example

```toml
[dependencies]
uniroute = { version = "0.3", features = ["axum"] } # or "actix", "rocket"
axum = "0.8"
tokio = { version = "1", features = ["full"] }
```

```rust,no_run
use tokio::net::TcpListener;
use uniroute::{Endpoint, Method, Router, adapters::axum_adapter, extract::Path};

async fn greet(name: Path<String>) -> String {
    format!("Hello, {}!", *name)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = Router::new().endpoint(
        Endpoint::path("/hello/{name}")
            .method(Method::GET)
            .handler(greet),
    )?;

    let app = axum::Router::new().fallback(axum_adapter::handler);
    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    axum_adapter::serve(listener, app, api).await?;
    Ok(())
}
```

Rust 1.100 or newer is required.

## License

[MIT](LICENSE)
