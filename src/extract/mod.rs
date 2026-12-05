mod app_data;
mod extension;
mod headers;
mod json_body;
mod path_params;
mod query_params;

pub use app_data::AppData;
pub use extension::Extension;
pub use headers::Headers;
pub use json_body::JsonBody;
pub use path_params::PathParams;
pub use query_params::QueryParams;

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

/// Extracts typed values from an HTTP request.
///
/// Extractors are used as handler arguments. Each extractor receives a
/// reference to the request and mutable access to the request payload,
/// and returns a future resolving to the extracted value.
///
/// The payload is mutable because some extractors, such as [`JsonBody`],
/// consume the request body. Extractors that only access request metadata
/// do not need to consume it.
///
/// Implement this trait to create custom extractors.
///
/// # Examples
///
/// A handler can use multiple extractors by declaring them as a tuple:
///
/// ```
/// use uniroute::{Endpoint, JsonBody, PathParams, QueryParams};
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct UserPath {
///     id: u64,
/// }
///
/// #[derive(Deserialize)]
/// struct Pagination {
///     page: u32,
/// }
///
/// #[derive(Deserialize)]
/// struct UpdateUser {
///     name: String,
/// }
///
/// let endpoint = Endpoint::path("/users/{id}")
///     .handler(
///         |(path, query, body): (
///             PathParams<UserPath>,
///             QueryParams<Pagination>,
///             JsonBody<UpdateUser>,
///         )| async move {
///             format!(
///                 "Updating user {} on page {}: {}",
///                 path.id,
///                 query.page,
///                 body.name
///             )
///         },
///     );
/// ```
///
/// # Implementations
///
/// Uniroute provides extractors for:
///
/// - [`AppData`] - application-wide shared data.
/// - [`Extension`] - request-specific extension data.
/// - [`Headers`] - HTTP request headers.
/// - [`JsonBody`] - JSON request bodies.
/// - [`PathParams`] - route path parameters.
/// - [`QueryParams`] - URL query parameters.
/// - [`Method`] - HTTP request method.
/// - [`http::Uri`] - request URI.
/// - [`HttpRequest`] - the incoming HTTP request.
/// - `()` - no arguments.
///
/// Standard [`Option`] and [`Result`] wrappers are also supported.
///
/// Tuples of extractors are supported up to twelve elements.
pub trait Extract: Sized {
    /// The error returned when extraction fails.
    type Error;

    /// The future returned by the extractor.
    type Future: Future<Output = Result<Self, Self::Error>>;

    /// Extracts a value from the given request and payload.
    ///
    /// The payload is mutable because body extractors may consume it.
    fn extract(req: &HttpRequest, payload: &mut Payload) -> Self::Future;
}

// -------------------- Implementations - Standard Types --------------------

// ----- Option

/// Extracts an optional value.
///
/// If the inner extractor succeeds, the result is `Some(value)`.
/// If it fails, the result is `None`.
///
/// Extraction errors are intentionally discarded.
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
    pub struct OptionFuture<F> {
        #[pin]
        future: F,
    }
}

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

/// Extracts a value while preserving extraction errors.
///
/// If the inner extractor succeeds, the result is `Ok(value)`.
/// If it fails, the error is converted into `E` and returned as `Err(error)`.
impl<T, E> Extract for Result<T, E>
where
    T: Extract,
    T::Error: Into<E>,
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
    pub struct ResultFuture<F, E> {
        #[pin]
        future: F,
        _marker: PhantomData<E>,
    }
}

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

/// Extracts the HTTP request.
impl Extract for HttpRequest {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(request: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(request.clone()))
    }
}

// ----- Method

/// Extracts the HTTP method of the request.
impl Extract for Method {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(request: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(request.method().clone()))
    }
}

// ----- URI

/// Extracts the URI of the request.
impl Extract for http::Uri {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(req.uri().clone()))
    }
}

// ----- Unit

/// Extracts the unit type.
///
/// This allows handlers that don't require any arguments.
impl Extract for () {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(_: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(()))
    }
}

// -------------------- Implementations - Tuples --------------------

pin_project! {
    #[project = ExtractProj]
    #[project_replace = ExtractReplaceProj]
    enum ExtractFuture<Fut, Output> {
        Future {
            #[pin]
            fut: Fut,
        },
        Done {
            output: Output,
        },
        Empty,
    }
}

#[doc(hidden)]
#[allow(non_snake_case)]
mod tuple_extract {
    use super::*;

    macro_rules! tuple_extract {
        ($fut:ident; $($T:ident),+) => {
            impl<$($T: Extract + 'static),+> Extract for ($($T,)+)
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
                pub struct $fut<$($T: Extract),+> {
                    $(
                        #[pin]
                        $T: ExtractFuture<$T::Future, $T>,
                    )+
                }
            }

            impl<$($T: Extract),+> Future for $fut<$($T),+>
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
