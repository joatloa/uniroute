# Changelog

## 0.3.0

### Changed behavior

- **Request bodies are limited to 2 MiB.** Reading more fails, and the router answers `413 Payload Too Large` unless `on_error` handles the error. Change the limit with `Router::body_limit` and `Endpoint::body_limit`; `usize::MAX` removes it.
- **Endpoints without a handler are rejected** with `RouteError::NoMethods`. They used to be ignored silently.
- **Only identical patterns share a route.** `GET /users/{id}` followed by `GET /users/me` is no longer a duplicate, and `DELETE /users/me` no longer answers `DELETE /users/42`. Ambiguous patterns such as `/users/{id}` and `/users/{name}` are rejected.
- **`HEAD` is answered by `GET` endpoints**, without the body. It used to return `405`. `Allow` headers list `HEAD` too. Register a `HEAD` endpoint for the same path to answer it differently.
- Actix: request bodies are no longer buffered before the router runs. Errors while reading them now reach `on_error`.
- Rocket: a body above Rocket's own `limits.bytes` is reported as too large. It used to be cut off silently.
- The API reference page loads a fixed version of Scalar and verifies its hash.

### Added

- `ConnectionInfo` and `HttpRequest::connection_info`: the scheme, local address and peer address of the connection.
- `HttpRequest::authority`: the host and port, in one form.
- Axum: the peer address, which `axum_adapter::serve` now provides.
- `Router::nest` and `Router::merge`.
- `Router::add_endpoint`, `add_endpoints`, `add_middleware` and `add_app_data`, for borrowed routers.
- `Router::openapi_script`, to host the reference page's script yourself.
- `PayloadTooLarge` and `UnirouteError::downcast_ref`.
- `TestRequest::peer_addr`.

### Performance

- Requests no longer copy the OpenAPI metadata, handlers and middleware. With 28 documented endpoints, the router takes about 4 µs per request instead of 50 µs.
- The OpenAPI document is generated once.
