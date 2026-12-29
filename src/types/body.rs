//! Type-erased request and response body types.
//!
//! These aliases and enums provide common body representations that allow
//! Uniroute to work with different HTTP adapters and concrete body
//! implementations.

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use bytes::Bytes;
use http_body::{Body, Frame};

use crate::error::UnirouteError;

// -------------------- Body Types --------------------

/// The body of an incoming HTTP request.
///
/// `Payload` erases the concrete body type supplied by an HTTP adapter and
/// pins it behind a trait object. This allows request bodies to be passed
/// through Uniroute's extraction and request-processing pipeline without
/// depending on a particular HTTP framework.
///
/// Body data is represented as [`Bytes`], and body errors are converted into
/// [`UnirouteError`]. The body must be `Send` so it can be used by
/// asynchronous request handlers.
pub type Payload = Pin<Box<dyn Body<Data = Bytes, Error = UnirouteError> + Send>>;

/// The default type-erased body used by Uniroute responses.
///
/// `BoxBody` allows responses with different concrete body implementations
/// to share a common body type. This is useful when response bodies are
/// produced by different handlers or middleware but need to pass through
/// the same response pipeline.
///
/// Body data is represented as [`Bytes`], and body errors are represented
/// as [`UnirouteError`]. The body must be `Send`.
pub type BoxBody = Pin<Box<dyn Body<Data = Bytes, Error = UnirouteError> + Send>>;

// -------------------- Either Body --------------------

/// A body that can contain one of two different concrete body types.
///
/// `EitherBody` is useful when a response can contain different body types
/// depending on a runtime condition, while still exposing a single body
/// type to the caller.
///
/// The [`Left`](EitherBody::Left) and [`Right`](EitherBody::Right) variants
/// identify which body type is stored.
pub enum EitherBody<L, R> {
    /// Contains a body of type `L`.
    Left(L),

    /// Contains a body of type `R`.
    Right(R),
}

impl<L, R> Body for EitherBody<L, R>
where
    L: Body<Data = Bytes>,
    R: Body<Data = Bytes>,
    L::Error: Into<UnirouteError>,
    R::Error: Into<UnirouteError>,
{
    type Data = Bytes;
    type Error = UnirouteError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        // EitherBody does not structurally pin its variants.
        // This is safe because we never move the inner body.
        unsafe {
            match self.get_unchecked_mut() {
                EitherBody::Left(body) => {
                    Pin::new_unchecked(body).poll_frame(cx).map_err(Into::into)
                }
                EitherBody::Right(body) => {
                    Pin::new_unchecked(body).poll_frame(cx).map_err(Into::into)
                }
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            EitherBody::Left(body) => body.is_end_stream(),
            EitherBody::Right(body) => body.is_end_stream(),
        }
    }

    fn size_hint(&self) -> http_body::SizeHint {
        match self {
            EitherBody::Left(body) => body.size_hint(),
            EitherBody::Right(body) => body.size_hint(),
        }
    }
}
