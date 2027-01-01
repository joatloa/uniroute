---
title: Installation
description: Add Uniroute, and the adapter for your server.
icon: download
---

You need Rust 1.100 or newer.

## In an application

Switch on the adapter for your framework:

<Tabs>
  <Tab title="Actix Web">

  ```toml
  [dependencies]
  uniroute = { version = "0.3", features = ["actix"] }
  actix-web = "4"
  ```

  </Tab>
  <Tab title="Axum">

  ```toml
  [dependencies]
  uniroute = { version = "0.3", features = ["axum"] }
  axum = "0.8"
  tokio = { version = "1", features = ["full"] }
  ```

  </Tab>
  <Tab title="Rocket">

  ```toml
  [dependencies]
  uniroute = { version = "0.3", features = ["rocket"] }
  rocket = "0.5.4"
  ```

  </Tab>
</Tabs>

To read and write JSON, also add:

```toml
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

## In a library

Leave the adapters off. The application that uses your library chooses one:

```toml
[dependencies]
uniroute = "0.3"
```
