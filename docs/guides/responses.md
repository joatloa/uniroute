---
title: Responses
description: What a handler can return, and how to set the status, headers and cookies.
icon: reply
---

## Return something simple

| A handler returns | The client receives |
|---|---|
| `&str` or `String` | `200` with text |
| Bytes | `200` with those bytes |
| `HttpResponse` | What you put in it |
| `Option<T>` | `T`, or `404` if it is `None` |
| `Result<T, E>` | `T` or `E`, whichever it is |

```rust
async fn find_name(/* ... */) -> Option<String> {
    Some("Ada".to_owned())
}
```

## Build a response

Start with the status, and finish with the body:

```rust
use serde_json::json;
use uniroute::{Cookie, HttpResponse};

async fn sign_in() -> HttpResponse {
    HttpResponse::Created()
        .insert_header(("x-request-id", "abc"))
        .cookie(Cookie::new("theme", "dark"))
        .json(json!({ "ok": true }))
}
```

| Finish with | Body |
|---|---|
| `json(value)` | Anything that `serde` can write |
| `body(value)` | Text or bytes |
| `streaming(body)` | Sent piece by piece |
| `finish()` | Empty |

There is a method for every usual status, such as `Ok`, `NotFound` and `TooManyRequests`. For a status that you only know at run time, use `HttpResponse::build(status)`.

`insert_header` replaces a header of the same name, and `append_header` adds another.

To delete a cookie in the browser, call `add_removal_cookie` on the finished response. It needs the same path and domain as the cookie.

## Return your own errors

`Err` doesn't become an error status by itself. Your error type decides what the client sees, by implementing `ToResponse`:

```rust
use uniroute::{HttpResponse, ToResponse, types::BoxBody};

enum TransferError {
    NoSuchAccount,
    NotEnoughMoney,
}

impl ToResponse for TransferError {
    type Body = BoxBody;

    fn to_response(self) -> HttpResponse<BoxBody> {
        match self {
            Self::NoSuchAccount => HttpResponse::NotFound().body("No such account"),
            Self::NotEnoughMoney => HttpResponse::Conflict().body("Not enough money"),
        }
    }
}

async fn transfer() -> Result<&'static str, TransferError> {
    Err(TransferError::NotEnoughMoney)
}
```

<Callout type="warning">
With `Result<String, String>`, an `Err` is sent with status `200`, because that is how text is sent.
</Callout>
