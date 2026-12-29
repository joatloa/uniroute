//! Shared by both test binaries.

use std::future::{Ready, ready};

use http_body_util::{BodyExt, Empty};
use uniroute::{HttpRequest, Payload, UnirouteError, extract::Extract};

// -------------------- Extractors --------------------

/// Takes the request body as it is.
pub struct TakePayload(pub Payload);

impl Extract for TakePayload {
    type Error = UnirouteError;
    type Future = Ready<Result<Self, UnirouteError>>;

    fn extract(_: &HttpRequest, payload: &mut Payload) -> Self::Future {
        let empty = Empty::<bytes::Bytes>::new().map_err(|never| match never {});
        ready(Ok(Self(std::mem::replace(payload, Box::pin(empty)))))
    }
}
