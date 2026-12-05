use std::pin::Pin;

use bytes::Bytes;
use http_body::Body;

use crate::error::UnirouteError;

/// Incoming request body stream.
pub type Payload = Pin<Box<dyn Body<Data = Bytes, Error = UnirouteError>>>;

/// Type-erased outgoing response body.
pub(crate) type BoxBody = Pin<Box<dyn Body<Data = Bytes, Error = UnirouteError>>>;

pub enum EitherBody<L, R> {
    Left(L),
    Right(R),
}
