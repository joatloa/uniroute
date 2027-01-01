---
title: How it works
description: Who does what, and the way of a request through Uniroute.
icon: lightbulb
---

<Diagram title="Your server comes first, and passes on what it has no route for">

```mermaid
flowchart LR
  client["Client"] --> server["<b>Your server</b><br/>Actix Web, Axum, Rocket"]:::yours
  server --> native["Its own routes"]:::yours
  server --> adapter["<b>Adapter</b><br/>takes the rest"] --> router["<b>Uniroute router</b><br/>your shared API"]:::yours
```

</Diagram>

**Your server framework** opens the port, accepts connections and runs its own routes. What it has no route for goes to **the adapter**, which translates it for **Uniroute**. The answer takes the same way back.

| Word | Meaning |
|---|---|
| **Router** | Holds all endpoints, and everything that they share |
| **Endpoint** | A path, its methods and a handler |
| **Handler** | Your async function that answers |
| **Extractor** | A handler's argument, which is read from the request |
| **Middleware** | Code that runs around handlers |
| **Hook** | Code that runs at one fixed point of every request |
| **Adapter** | Connects a router to a server framework |

## The way of a request

<Diagram title="The way of a request. Strong outlines are your code">

```mermaid
flowchart TB
  request(["Request"]) --> outer["Router middleware"]:::yours
  outer --> before["on_request hook"]:::yours
  before --> route{"Is there<br/>a route?"}
  route -->|yes| inner["Endpoint middleware"]:::yours
  inner --> extract["Extractors<br/>read the arguments"] --> handler["<b>Handler</b>"]:::yours
  handler --> back["Back through<br/>the middleware"]
  route -->|"no: 404 or 405"| back
  back --> after["on_response hook"]:::yours --> response(["Response"])
```

</Diagram>

1. **Router middleware** sees every request, even those for unknown paths.
2. The **`on_request` hook** can change the request, or answer at once.
3. **The route** is looked up. An unknown path gives `404`, and a wrong method `405`.
4. **Endpoint middleware** runs only for this endpoint.
5. **Extractors** read the arguments of your handler.
6. **Your handler** runs.
7. The response goes **back through the middleware**, in reverse order.
8. The **`on_response` hook** sees every response last.

If something fails on the way, the [`on_error` hook](../guides/errors.md) turns the error into a response. That one also passes `on_response`.
