---
title: Shared data
description: Give handlers a database pool, settings or a service.
icon: database
---

Register a value once, and ask for it with `Data` in any handler:

```rust
use uniroute::{Endpoint, Method, RouteError, Router, extract::Data};

struct Settings {
    name: String,
}

async fn about(settings: Data<Settings>) -> String {
    format!("This is {}", settings.name)
}

fn api() -> Result<Router, RouteError> {
    Router::new()
        .app_data(Settings { name: "Accounts".to_owned() })
        .endpoint(Endpoint::path("/about").method(Method::GET).handler(about))
}
```

- **Values are found by their type.** A second value of the same type replaces the first. To have two strings, wrap each in a struct of its own.
- **All requests share one value.** To change it, put it in a `Mutex` or an atomic.
- **Cloning `Data` is cheap.** It doesn't copy the value.
- **If you forget to register it,** the request fails with `500`. A [test](./testing.md) finds this quickly.

Middleware and hooks don't have arguments to choose. They use `request.app_data::<Settings>()`.
