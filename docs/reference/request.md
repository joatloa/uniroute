---
title: HttpRequest
description: Everything that you can ask a request.
icon: file-search
---

Handlers, middleware and hooks can use `HttpRequest`. It doesn't contain the body, and cloning it is cheap.

| Method | Returns |
|---|---|
| `method()`, `uri()`, `version()` | The first line of the request |
| `path()` | The path, without the query |
| `query_string()` | What follows the `?` |
| `headers()` | All headers |
| `content_type()`, `content_length()` | Two common ones |
| `cookie(name)`, `cookies()` | Cookies, decoded. `cookie_raw` and `cookies_raw` leave them as they are |
| `param(name)` | A parameter of the path. Empty in router middleware |
| `route_pattern()` | The path as you registered it, such as `/users/{id}` |
| `app_data::<T>()` | [Shared data](../guides/shared-data.md) |
| `extensions()`, `extension::<T>()` | What middleware left for the handler |
| `host()`, `scheme()`, `is_secure()` | How the client reached the server |
| `peer_addr()` | The address at the other end of the connection |

## Behind a proxy

`peer_addr`, `scheme` and `is_secure` describe the connection to **your server**. Behind a reverse proxy, that is the proxy and not the user.

Uniroute doesn't read headers such as `X-Forwarded-For`, because anybody can send them. Only your application knows whether there is a proxy that it can trust.
