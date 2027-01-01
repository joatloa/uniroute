---
title: API documentation
label: Overview
description: The OpenAPI document and the page that come with every router.
icon: file-json
---

OpenAPI is a standard way to describe an HTTP API. Tools can read it to show documentation or to write clients. Every router serves two addresses:

| Address | What it is |
|---|---|
| `/api/openapi.json` | The description, for tools |
| `/api/reference` | A page to read and try out the API, made with Scalar |

## Settings

```rust
use uniroute::{OpenApiConfig, Router};

let router = Router::new().openapi_config(
    OpenApiConfig::new("Accounts API", "1.0.0")
        .reference_path("/docs")
        .json_path("/docs/openapi.json"),
);
```

| Method | Effect |
|---|---|
| `reference_path`, `json_path` | Changes an address |
| `without_reference()` | Leaves out the page |
| `without_json()` | Leaves out the description |
| `disabled()` | Leaves out both |

<Callout type="warning" title="Everybody can read them">
Turn them off with `disabled()` if outsiders shouldn't see a list of your endpoints.
</Callout>

The page loads a fixed version of Scalar from jsDelivr, and the browser checks that the file wasn't changed. To host it yourself, pass its address to `openapi_script`.

## Describe your endpoints

There are two ways, and you can mix them:

<Cards>
  <Card title="By hand" icon="pencil" href="./by-hand.md">Add a description to an endpoint. No macros.</Card>
  <Card title="With Utoipa" icon="wand" href="./utoipa.md">Take it from a macro on the handler, including the types.</Card>
</Cards>

You can also import a finished Utoipa document with `openapi_document`.

## Get the document in code

`router.openapi("Accounts API", "1.0.0")` returns it, for example to save it in a test. It also reports mistakes: two operations with the same ID, or a path parameter that isn't described.
