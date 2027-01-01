---
title: Uniroute
label: Introduction
template: landing
---

Uniroute lets you write routes and handlers that don't belong to one server framework. Whoever uses your API plugs it into the server that they already have.

<Diagram title="Your server comes first, and passes on what it has no route for">

```mermaid
flowchart LR
  client["Client"] --> server["<b>Your server</b><br/>Actix Web, Axum, Rocket"]:::yours
  server --> native["Its own routes"]:::yours
  server --> adapter["<b>Adapter</b><br/>takes the rest"] --> router["<b>Uniroute router</b><br/>your shared API"]:::yours
```

</Diagram>

```rust
use uniroute::{Endpoint, Method, RouteError, Router, extract::Path};

async fn greet(name: Path<String>) -> String {
    format!("Hello, {}!", *name)
}

fn api() -> Result<Router, RouteError> {
    Router::new().endpoint(
        Endpoint::path("/hello/{name}")
            .method(Method::GET)
            .handler(greet),
    )
}
```

## Is it for you?

| You are writing | Use Uniroute? |
|---|---|
| A library with HTTP endpoints, such as sign-in or an admin panel | **Yes.** Your users can keep their framework |
| An API that has to run on more than one framework | Yes |
| An application on one framework | Probably not. Use the framework directly |

Uniroute isn't a web server. Your framework still opens the port and accepts connections.

## What you get

<Cards>
  <Card title="Typed requests" icon="braces" href="./guides/reading-requests.md">JSON, path and query arrive in your handler as Rust types.</Card>
  <Card title="Simple responses" icon="reply" href="./guides/responses.md">Return text, JSON, an Option or a Result.</Card>
  <Card title="Middleware and hooks" icon="layers" href="./guides/middleware.md">Run code around every request, or around one endpoint.</Card>
  <Card title="API documentation" icon="file-json" href="./openapi/overview.md">An OpenAPI document and a page to read it, built in.</Card>
  <Card title="Tests without a server" icon="flask-conical" href="./guides/testing.md">Send requests straight to your router.</Card>
  <Card title="Three servers" icon="server" href="./servers/actix-web.md">Actix Web 4, Axum 0.8 and Rocket 0.5.</Card>
</Cards>
