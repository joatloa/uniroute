---
title: Your first API
label: First API
description: Write one endpoint and run it on the server of your choice.
icon: play
---

<Steps>
  <Step title="Write the API">

  This part doesn't know which server it will run on:

  ```rust
  use serde_json::json;
  use uniroute::{Endpoint, HttpResponse, Method, RouteError, Router};

  async fn health() -> HttpResponse {
      HttpResponse::Ok().json(json!({ "status": "ok" }))
  }

  pub fn api() -> Result<Router, RouteError> {
      Router::new().endpoint(
          Endpoint::path("/health")
              .method(Method::GET)
              .handler(health),
      )
  }
  ```

  </Step>
  <Step title="Plug it into a server">

  <Tabs>
  <Tab title="Actix Web">

  ```rust,ignore title="src/main.rs"
  use actix_web::{App, HttpServer, web};
  use uniroute::adapters::actix_adapter;

  #[actix_web::main]
  async fn main() -> std::io::Result<()> {
      let api = web::Data::new(api().expect("the routes are valid"));

      HttpServer::new(move || {
          App::new()
              .app_data(api.clone())
              .default_service(web::to(actix_adapter::handler))
      })
      .bind(("127.0.0.1", 8080))?
      .run()
      .await
  }
  ```

  </Tab>
  <Tab title="Axum">

  ```rust,ignore title="src/main.rs"
  use tokio::net::TcpListener;
  use uniroute::adapters::axum_adapter;

  #[tokio::main]
  async fn main() -> std::io::Result<()> {
      let api = api().expect("the routes are valid");
      let app = axum::Router::new().fallback(axum_adapter::handler);

      let listener = TcpListener::bind("127.0.0.1:8080").await?;
      axum_adapter::serve(listener, app, api).await
  }
  ```

  </Tab>
  <Tab title="Rocket">

  ```rust,ignore title="src/main.rs"
  use uniroute::adapters::rocket_adapter;

  #[rocket::main]
  async fn main() -> Result<(), rocket::Error> {
      let api = api().expect("the routes are valid");
      rocket_adapter::serve(rocket::build(), api).await?;
      Ok(())
  }
  ```

  </Tab>
  </Tabs>

  </Step>
  <Step title="Try it">

  Start it with `cargo run`, then send a request. Rocket uses port 8000 unless you change it.

  <Terminal>

  ```text
  $ curl http://127.0.0.1:8080/health
  {"status":"ok"}
  ```

  </Terminal>

  </Step>
</Steps>

Now open `http://127.0.0.1:8080/api/reference` in a browser. Uniroute has written [documentation for your API](../openapi/overview.md) already. You can turn it off.

Complete projects for each server are in [`examples`](https://github.com/joatloa/uniroute/tree/main/examples).
