//! Request extractors.
//!
//! This module provides the [`Extract`] trait and the built-in extractors
//! used to obtain typed values from an incoming HTTP request.
//!
//! Extractors are declared as handler arguments. Uniroute invokes them
//! before calling the handler and supplies the extracted values as the
//! handler's arguments.
//!
//! Each extractor receives a reference to the [`HttpRequest`](crate::HttpRequest)
//! and mutable access to the request [`Payload`](crate::types::Payload).
//! The mutable payload allows body extractors to consume the request body,
//! while metadata extractors can leave it untouched.
//!
//! # Built-in extractors
//!
//! - [`Data`] extracts application data registered on the router.
//! - [`Extension`] extracts a cloned value from request extensions.
//! - [`Headers`] extracts a clone of the request headers.
//! - [`Json`] reads and deserializes a JSON request body.
//! - [`Path`] deserializes route path parameters.
//! - [`Query`] deserializes URL query parameters.
//!
//! The following types can also be extracted directly:
//!
//! - [`HttpRequest`](crate::HttpRequest), for access to the complete request.
//! - [`Method`](http::Method), for the request's HTTP method.
//! - [`http::Uri`], for the request URI.
//! - `()`, for handlers that do not require arguments.
//!
//! Standard [`Option`] and [`Result`] wrappers can be used to change how
//! extraction failures are handled. Tuples of extractors can be used to
//! supply multiple handler arguments; every extractor in the tuple receives
//! the same mutable payload. A body-consuming extractor therefore affects
//! what later extractors can read, so a handler should normally use at most
//! one body-consuming extractor.
//!
//! # Using extractors
//!
//! A handler can declare one extractor as its argument:
//!
//! ```
//! use uniroute::{Endpoint, extract::Path};
//!
//! let endpoint = Endpoint::path("/users/{id}")
//!     .handler(|path: Path<u64>| async move {
//!         format!("User ID: {}", *path)
//!     });
//! ```
//!
//! Multiple extractors can be combined into a tuple:
//!
//! ```
//! use serde::Deserialize;
//! use uniroute::{Endpoint, extract::{Json, Path, Query}};
//!
//! #[derive(Deserialize)]
//! struct Pagination {
//!     page: u32,
//! }
//!
//! #[derive(Deserialize)]
//! struct UpdateUser {
//!     name: String,
//! }
//!
//! let endpoint = Endpoint::path("/users/{id}")
//!     .handler(
//!         |(path, query, body): (
//!             Path<u64>,
//!             Query<Pagination>,
//!             Json<UpdateUser>,
//!         )| async move {
//!             format!(
//!                 "Updating user {} on page {}: {}",
//!                 *path,
//!                 query.page,
//!                 body.name
//!             )
//!         },
//!     );
//! ```
//!
//! # Handling extraction failures
//!
//! By default, an extraction failure is returned from the extractor and
//! propagated through request handling.
//!
//! Wrapping an extractor in [`Option`] changes this behavior: a successful
//! extraction becomes `Some(value)`, while a failed extraction becomes
//! `None`. The original extraction error is discarded. Any side effects that
//! occurred before the failure remain; for example, [`Json`] takes the body
//! payload before attempting JSON deserialization.
//!
//! Wrapping an extractor in [`Result`] preserves the extraction outcome:
//! successful extraction becomes `Ok(value)`, and a failed extraction
//! becomes `Err(error)`. The error must be convertible into the selected
//! error type.
//!
//! # Implementing custom extractors
//!
//! Implement [`Extract`] to make an application-specific type available
//! as a handler argument. The implementation defines the error type,
//! extraction future, and logic for obtaining the value from the request.
//! The payload is shared sequentially across extractors in a handler argument
//! tuple, so a custom extractor that consumes it should document that behavior.
//!
//! The extraction future must be `Send`, allowing extracted handler
//! arguments to be used by Uniroute's asynchronous handler pipeline.

mod body;
mod data;
mod extension;
mod headers;
mod path;
mod query;

pub use body::Json;
pub use data::Data;
pub use extension::Extension;
pub use headers::Headers;
pub use path::Path;
pub use query::Query;

use std::{
    convert::Infallible,
    future::{Future, Ready, ready},
    marker::PhantomData,
    pin::Pin,
    task::{Context, Poll},
};

use http::Method;
use pin_project_lite::pin_project;

use crate::{UnirouteError, request::HttpRequest, types::Payload};

/// Extracts a typed value from an HTTP request.
///
/// Extractors are used as handler arguments. Uniroute invokes each
/// extractor before calling the handler and supplies the resulting values
/// as the handler's arguments.
///
/// An extractor receives:
///
/// - A shared reference to the [`HttpRequest`].
/// - Mutable access to the request [`Payload`].
///
/// The payload is mutable because some extractors, such as [`Json`],
/// consume the request body. Extractors that only access request metadata
/// do not need to consume it.
///
/// Implement this trait to create custom extractors.
///
/// # Associated types
///
/// - [`Error`](Self::Error) is the error returned when extraction fails.
/// - [`Future`](Self::Future) is the asynchronous computation that produces
///   the extracted value.
///
/// The extraction future must implement `Send`, so it can be used by
/// Uniroute's asynchronous handler pipeline.
///
/// # Example
///
/// A custom extractor can read a value from the request and return it
/// immediately:
///
/// ```
/// use std::future::{Ready, ready};
///
/// use uniroute::{
///     HttpRequest,
///     UnirouteError,
///     extract::Extract,
///     types::Payload,
/// };
///
/// struct RequestPath(String);
///
/// impl Extract for RequestPath {
///     type Error = UnirouteError;
///     type Future = Ready<Result<Self, Self::Error>>;
///
///     fn extract(
///         request: &HttpRequest,
///         _: &mut Payload,
///     ) -> Self::Future {
///         ready(Ok(Self(request.path().to_string())))
///     }
/// }
/// ```
///
/// # Tuple extraction
///
/// Tuples allow multiple extractors to be declared as a single handler
/// argument. Uniroute supports tuples containing up to twelve extractors.
pub trait Extract: Sized {
    /// The error returned when extraction fails.
    type Error;

    /// The future returned by the extractor.
    ///
    /// The future must be `Send` so it can participate in Uniroute's
    /// asynchronous request-handling pipeline.
    type Future: Future<Output = Result<Self, Self::Error>> + Send;

    /// Extracts a value from the given request and payload.
    ///
    /// The payload is mutable because body extractors may consume it.
    fn extract(req: &HttpRequest, payload: &mut Payload) -> Self::Future;
}

// -------------------- Implementations - Standard Types --------------------

// ----- Option

/// Converts extraction success or failure into an optional value.
///
/// - Successful extraction produces `Some(value)`.
/// - Failed extraction produces `None`.
///
/// The original extraction error is discarded. Use [`Result<T, E>`]
/// when the handler needs to inspect or handle the extraction error.
impl<T> Extract for Option<T>
where
    T: Extract,
{
    type Error = Infallible;
    type Future = OptionFuture<T::Future>;

    fn extract(req: &HttpRequest, payload: &mut Payload) -> Self::Future {
        OptionFuture {
            future: T::extract(req, payload),
        }
    }
}

pin_project! {
    /// Future returned by the [`Option<T>`] extractor.
    ///
    /// Resolves to `Some(value)` when the inner extractor succeeds and
    /// `None` when it fails.
    pub struct OptionFuture<F> {
        #[pin]
        future: F,
    }
}

/// Polls the inner extractor and converts its result into an `Option`.
impl<F, T, E> Future for OptionFuture<F>
where
    F: Future<Output = Result<T, E>>,
{
    type Output = Result<Option<T>, Infallible>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        match this.future.poll(cx) {
            Poll::Ready(Ok(value)) => Poll::Ready(Ok(Some(value))),
            Poll::Ready(Err(_)) => Poll::Ready(Ok(None)),
            Poll::Pending => Poll::Pending,
        }
    }
}

// ----- Result

/// Preserves the result of an inner extractor.
///
/// - Successful extraction produces `Ok(value)`.
/// - Failed extraction produces `Err(error)`.
///
/// The inner error is converted into `E` using [`Into`]. The outer
/// extraction itself is infallible because the extraction outcome is
/// represented by the returned `Result<T, E>` value.
impl<T, E> Extract for Result<T, E>
where
    T: Extract,
    T::Error: Into<E>,
    E: Send,
{
    type Error = Infallible;
    type Future = ResultFuture<T::Future, E>;

    fn extract(req: &HttpRequest, payload: &mut Payload) -> Self::Future {
        ResultFuture {
            future: T::extract(req, payload),
            _marker: PhantomData,
        }
    }
}

pin_project! {
    /// Future returned by the [`Result<T, E>`] extractor.
    ///
    /// Resolves to an outer successful extraction containing the inner
    /// extraction result.
    pub struct ResultFuture<F, E> {
        #[pin]
        future: F,
        _marker: PhantomData<E>,
    }
}

/// Polls the inner extractor and converts its error into `E`.
impl<F, T, E, InnerError> Future for ResultFuture<F, E>
where
    F: Future<Output = Result<T, InnerError>>,
    InnerError: Into<E>,
{
    type Output = Result<Result<T, E>, Infallible>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        match this.future.poll(cx) {
            Poll::Ready(result) => Poll::Ready(Ok(result.map_err(Into::into))),
            Poll::Pending => Poll::Pending,
        }
    }
}

// ----- HttpRequest

/// Extracts a clone of the incoming [`HttpRequest`].
///
/// Since `HttpRequest` is a shared request handle, cloning it does not
/// duplicate the underlying request data.
impl Extract for HttpRequest {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(request: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(request.clone()))
    }
}

// ----- Method

/// Extracts the HTTP method used by the incoming request.
///
/// The method is cloned from the request metadata.
impl Extract for Method {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(request: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(request.method().clone()))
    }
}

// ----- URI

/// Extracts the request URI.
///
/// The URI is cloned from the request metadata.
impl Extract for http::Uri {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(req.uri().clone()))
    }
}

// ----- Unit

/// Extracts the unit value.
///
/// This implementation allows handlers with no arguments to use the
/// extractor interface.
impl Extract for () {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(_: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(()))
    }
}

// -------------------- Implementations - Tuples --------------------

pin_project! {
    /// Internal state of a tuple extractor's individual extraction future.
    ///
    /// Each tuple element transitions from `Future` to `Done` as its
    /// extraction completes. Once the tuple has been assembled, the state
    /// is replaced with `Empty`.
    #[project = ExtractProj]
    #[project_replace = ExtractReplaceProj]
    enum ExtractFuture<Fut, Output> {
        /// The extractor is still being polled.
        Future {
            #[pin]
            fut: Fut,
        },
        /// The extractor has completed successfully.
        Done {
            output: Output,
        },
        /// The result has been moved out of the state.
        Empty,
    }
}

#[doc(hidden)]
#[allow(non_snake_case)]
mod tuple_extract {
    use super::*;

    /// Generates tuple extractor implementations for a given arity.
    ///
    /// Each generated extractor starts the component extractors using the
    /// same request and mutable payload, then polls their futures and
    /// assembles their successful outputs into a tuple.
    macro_rules! tuple_extract {
        ($fut:ident; $($T:ident),+) => {
            impl<$($T: Extract + Send + 'static),+> Extract for ($($T,)+)
            where
                $(
                    $T::Error: Into<UnirouteError>,
                )+
            {
                type Error = UnirouteError;
                type Future = $fut<$($T),+>;

                fn extract(
                    req: &HttpRequest,
                    payload: &mut Payload,
                ) -> Self::Future {
                    $fut {
                        $(
                            $T: ExtractFuture::Future {
                                fut: $T::extract(req, payload),
                            },
                        )+
                    }
                }
            }

            pin_project! {
                /// Future used to extract every element of a tuple.
                pub struct $fut<$($T: Extract),+> {
                    $(
                        #[pin]
                        $T: ExtractFuture<$T::Future, $T>,
                    )+
                }
            }

            impl<$($T: Extract + Send),+> Future for $fut<$($T),+>
            where
                $(
                    $T::Error: Into<UnirouteError>,
                )+
            {
                type Output = Result<($($T,)+), UnirouteError>;

                fn poll(
                    self: Pin<&mut Self>,
                    cx: &mut Context<'_>,
                ) -> Poll<Self::Output> {
                    let mut this = self.project();

                    let mut ready = true;

                    $(
                        match this.$T.as_mut().project() {
                            ExtractProj::Future { fut } => {
                                match fut.poll(cx) {
                                    Poll::Ready(Ok(output)) => {
                                        let _ = this.$T
                                            .as_mut()
                                            .project_replace(
                                                ExtractFuture::Done { output },
                                            );
                                    }
                                    Poll::Ready(Err(err)) => {
                                        return Poll::Ready(Err(err.into()));
                                    }
                                    Poll::Pending => {
                                        ready = false;
                                    }
                                }
                            }
                            ExtractProj::Done { .. } => {}
                            ExtractProj::Empty => {
                                unreachable!("Extract polled after completion");
                            }
                        }
                    )+

                    if ready {
                        Poll::Ready(Ok((
                            $(
                                match this.$T.project_replace(
                                    ExtractFuture::Empty,
                                ) {
                                    ExtractReplaceProj::Done { output } => output,
                                    _ => unreachable!(
                                        "Extractor future was not completed"
                                    ),
                                },
                            )+
                        )))
                    } else {
                        Poll::Pending
                    }
                }
            }
        };
    }

    tuple_extract! { TupleExtract1; A }
    tuple_extract! { TupleExtract2; A, B }
    tuple_extract! { TupleExtract3; A, B, C }
    tuple_extract! { TupleExtract4; A, B, C, D }
    tuple_extract! { TupleExtract5; A, B, C, D, E }
    tuple_extract! { TupleExtract6; A, B, C, D, E, F }
    tuple_extract! { TupleExtract7; A, B, C, D, E, F, G }
    tuple_extract! { TupleExtract8; A, B, C, D, E, F, G, H }
    tuple_extract! { TupleExtract9; A, B, C, D, E, F, G, H, I }
    tuple_extract! { TupleExtract10; A, B, C, D, E, F, G, H, I, J }
    tuple_extract! { TupleExtract11; A, B, C, D, E, F, G, H, I, J, K }
    tuple_extract! { TupleExtract12; A, B, C, D, E, F, G, H, I, J, K, L }
}
