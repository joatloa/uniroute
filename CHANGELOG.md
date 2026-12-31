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
- **Rust 1.100 or newer is required.** The Rocket adapter requires Rocket 0.5.4 or newer.
- Actix: an error without an `on_error` handler becomes an empty `500` response, like in the other adapters. Its text used to be sent to the client.
- Rocket: a response whose body fails is aborted. The client used to receive the part before the failure as if it were complete.
- OpenAPI: a catch-all parameter such as `{*path}` is documented as `path`, and the path as `/files/{path}`. It had to be named `*path` before. Documenting the same method for `/files/{path}` and `/files/{*path}` is now a duplicate operation. Escaped braces no longer count as a parameter.
- **Path parameters are percent-decoded.** `/users/ada%20l` captures `ada l` instead of `ada%20l`, in `HttpRequest::param`, `HttpRequest::match_info` and `extract::Path`. A decoded value can contain a `/`. Remove your own decoding, if any.
- `HttpResponseBuilder::json` keeps a content type that was set before, such as `application/problem+json`.
- `HttpRequest::host` includes the port of an absolute URI, as it already did for the `Host` header.

- **Breaking:** `RequestHead::peer_addr` is now part of `RequestHead::connection`, a `ConnectionInfo`. `HttpRequest::connection_info` returns a reference to it. It is no longer a request extension.
- **Breaking:** `RequestHead`, `UnirouteError` and `RouteError` are `#[non_exhaustive]`. Create a `RequestHead` with `new` or `default`.
- **`on_response` runs once for every response, after all middleware.** It used to run only for responses of handlers, before the middleware.
- **Errors of the client no longer become `500`.** Without `on_error`, invalid JSON, for example, is answered with `400`.
- Missing `Data` and `Extension` values are `UnirouteError::Internal`, because the client did not cause them.

### Removed

- **Breaking:** `RouteError::UtoipaPathMismatch`, which could never be returned.

### Added

- `ConnectionInfo` and `HttpRequest::connection_info`: the scheme, local address and peer address of the connection.
- `UnirouteError::status`: the status that suits an error.
- `TestRequest::connection`.
- `HttpRequest::authority`: the host and port, in one form.
- `HttpRequest::route_pattern`: the registered pattern of the path, which router middleware can already read.
- Axum: the peer address, which `axum_adapter::serve` now provides.
- `Router::nest` and `Router::merge`.
- `Endpoint::path_pattern` and `Endpoint::allowed_methods`, to inspect an endpoint before it is registered.
- `Router::add_endpoint`, `add_endpoints`, `add_middleware` and `add_app_data`, for borrowed routers.
- `Router::openapi_script`, to host the reference page's script yourself.
- `PayloadTooLarge` and `UnirouteError::downcast_ref`.
- `TestRequest::peer_addr`.

### Performance

- Requests no longer copy the OpenAPI metadata, handlers and middleware. With 28 documented endpoints, the router takes about 4 µs per request instead of 50 µs.
- The OpenAPI document is generated once.
