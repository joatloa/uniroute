use std::pin::Pin;

use bytes::Bytes;
use http_body::Body;

use crate::error::UnirouteError;

/// The stream of bytes received in an incoming HTTP request.
///
/// The body is type-erased and pinned so request payloads can be handled
/// independently of the concrete body type provided by an HTTP adapter.
/// Body errors are converted into [`UnirouteError`].
pub type Payload = Pin<Box<dyn Body<Data = Bytes, Error = UnirouteError>>>;

/// A type-erased HTTP response body.
///
/// This is the default body type used by Uniroute responses. It allows
/// responses with different concrete body implementations to share a
/// common type. Body data is represented as [`Bytes`], and body errors
/// are represented as [`UnirouteError`].
pub(crate) type BoxBody = Pin<Box<dyn Body<Data = Bytes, Error = UnirouteError>>>;

/// A body that can contain one of two different body types.
///
/// This is useful when a response can produce different body types
/// depending on a runtime condition, while still exposing a single
/// concrete body type.
///
/// The [`Left`](EitherBody::Left) and [`Right`](EitherBody::Right)
/// variants identify which body type is stored.
pub enum EitherBody<L, R> {
    /// Contains a body of type `L`.
    Left(L),

    /// Contains a body of type `R`.
    Right(R),
}
