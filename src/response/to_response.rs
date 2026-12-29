//! Conversion of handler return values into HTTP responses.

use std::{borrow::Cow, convert::Infallible};

use bytes::{Bytes, BytesMut};
use http::Response;
use http_body::Body;
use http_body_util::{BodyExt, Full, combinators::MapErr};

use crate::{
    HttpResponse, HttpResponseBuilder, UnirouteError,
    types::{BoxBody, EitherBody},
};

// -------------------- ToResponse --------------------

/// Converts a handler return value into an HTTP response.
///
/// Uniroute uses this trait to adapt handler outputs into
/// [`HttpResponse`] values. This allows handlers to return convenient
/// application values instead of constructing an HTTP response manually.
///
/// Implementations are provided for:
///
/// - [`HttpResponse`] and [`http::Response`] values.
/// - [`Option`] values, where `None` produces a `404 Not Found` response.
/// - [`Result`] values, where either branch is converted into a response.
/// - Common byte-oriented and text types.
/// - Mutable byte buffers.
///
/// The associated [`Body`](Self::Body) type identifies the concrete HTTP
/// body produced by the conversion. It must implement [`Body`] with
/// [`Bytes`] as its data type and [`UnirouteError`] as its error type.
///
/// Different implementations can retain their own body types rather than
/// requiring every response to use the same concrete body.
///
/// # Example
///
/// A handler can return a value that implements `ToResponse` directly:
///
/// ```
/// use uniroute::Endpoint;
///
/// let endpoint = Endpoint::path("/")
///     .handler(|| async {
///         "Hello, world!".to_string()
///     });
/// ```
///
/// The returned `String` is converted into a response with the
/// `text/plain; charset=utf-8` content type.
///
/// # Optional responses
///
/// Returning an `Option` allows a handler to represent a resource that
/// might not exist:
///
/// ```
/// use uniroute::ToResponse;
///
/// let response = Some("Alice".to_string()).to_response();
/// let not_found = Option::<String>::None.to_response();
///
/// assert_eq!(response.status(), http::StatusCode::OK);
/// assert_eq!(not_found.status(), http::StatusCode::NOT_FOUND);
/// ```
///
/// `Some(value)` is converted using the contained value's `ToResponse`
/// implementation. `None` produces a `404 Not Found` response.
///
/// # Result responses
///
/// Returning a `Result` allows either the success value or error value
/// to determine the response. The `Err` branch is **not** automatically
/// assigned an error status; its type must produce the status you want:
///
/// ```
/// use uniroute::{HttpResponse, ToResponse, types::BoxBody};
///
/// struct InvalidInput;
///
/// impl ToResponse for InvalidInput {
///     type Body = BoxBody;
///
///     fn to_response(self) -> HttpResponse<Self::Body> {
///         HttpResponse::BadRequest().body("The supplied input is invalid")
///     }
/// }
///
/// let result: Result<String, InvalidInput> = Err(InvalidInput);
/// let response = result.to_response();
///
/// assert_eq!(response.status(), http::StatusCode::BAD_REQUEST);
/// ```
///
/// Both branches can use different body types. The resulting response
/// uses [`EitherBody`] to represent either body without erasing its type.
///
/// The status and other response metadata are determined by the respective
/// [`ToResponse`] implementations, not by whether the value is `Ok` or `Err`.
///
/// # Custom implementations
///
/// Implement this trait for application-specific types when they should
/// be returned directly from handlers.
///
/// ```
/// use bytes::Bytes;
/// use uniroute::{HttpResponse, ToResponse};
///
/// struct Accepted;
///
/// impl ToResponse for Accepted {
///     type Body = uniroute::types::BoxBody;
///
///     fn to_response(self) -> HttpResponse<Self::Body> {
///         HttpResponse::Accepted().body("Accepted")
///     }
/// }
/// ```
pub trait ToResponse {
    /// The concrete HTTP body type produced by this conversion.
    ///
    /// The body must produce [`Bytes`], use [`UnirouteError`] as its error
    /// type, be `Send`, and have a `'static` lifetime.
    ///
    /// This type is preserved by the conversion. It does not have to be
    /// [`BoxBody`], although handlers that are erased into Uniroute's
    /// handler representation must satisfy the body bounds required by
    /// that representation.
    type Body: Body<Data = Bytes, Error = UnirouteError> + Send + 'static;

    /// Converts the value into an HTTP response.
    ///
    /// Implementations determine the response status, headers, and body
    /// appropriate for the value being converted.
    fn to_response(self) -> HttpResponse<Self::Body>;
}

// -------------------- Existing responses --------------------

impl<B> ToResponse for HttpResponse<B>
where
    B: Body<Data = Bytes, Error = UnirouteError> + Send + 'static,
{
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self
    }
}

impl<B> ToResponse for Response<B>
where
    B: Body<Data = Bytes, Error = UnirouteError> + Send + 'static,
{
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        HttpResponse::from_response(self)
    }
}

impl ToResponse for HttpResponseBuilder {
    type Body = BoxBody;

    #[inline]
    fn to_response(mut self) -> HttpResponse<Self::Body> {
        self.finish()
    }
}

// -------------------- Option --------------------

/// Converts an optional response value into an HTTP response.
///
/// - `Some(value)` converts the contained value using its [`ToResponse`]
///   implementation.
/// - `None` produces a `404 Not Found` response with an empty body.
///
/// The associated body type is [`EitherBody`], which can represent either
/// the inner response body or the boxed empty body used for the `404`
/// response.
///
/// This allows both branches to produce one statically known response
/// body type even though they originate from different body types.
impl<T> ToResponse for Option<T>
where
    T: ToResponse,
{
    type Body = EitherBody<T::Body, BoxBody>;

    fn to_response(self) -> HttpResponse<Self::Body> {
        match self {
            Some(value) => value
                .to_response()
                .map_body(|_, body| EitherBody::Left(body)),

            None => HttpResponse::NotFound().message_body(EitherBody::Right(empty_box_body())),
        }
    }
}

// -------------------- Result --------------------

/// Converts a result into an HTTP response.
///
/// - `Ok(value)` converts the contained value using its [`ToResponse`]
///   implementation.
/// - `Err(error)` converts the error using its [`ToResponse`]
///   implementation.
///
/// The success and error values may produce different body types.
/// The associated body type is [`EitherBody`], allowing both body types
/// to be represented without boxing or requiring them to be identical.
///
/// This implementation does not assign a status code based on whether
/// the value is `Ok` or `Err`. The status and other response metadata are
/// determined by the respective [`ToResponse`] implementations.
impl<T, E> ToResponse for Result<T, E>
where
    T: ToResponse,
    E: ToResponse,
{
    type Body = EitherBody<T::Body, E::Body>;

    fn to_response(self) -> HttpResponse<Self::Body> {
        match self {
            Ok(value) => value
                .to_response()
                .map_body(|_, body| EitherBody::Left(body)),

            Err(error) => error
                .to_response()
                .map_body(|_, body| EitherBody::Right(body)),
        }
    }
}

// -------------------- Byte responders --------------------

/// Implements `ToResponse` for byte-oriented response values.
///
/// The generated implementations convert the supplied byte data into
/// [`Bytes`], wrap it in a full response body, and set the content type
/// to `application/octet-stream`.
///
/// The resulting body type is `FullBody`.
macro_rules! impl_body_responder {
    ($res:ty, $bytes:expr) => {
        impl ToResponse for $res {
            type Body = FullBody;

            #[inline]
            fn to_response(self) -> HttpResponse<Self::Body> {
                let bytes: Bytes = ($bytes)(self);

                response_with_content_type(full_body(bytes), "application/octet-stream")
            }
        }
    };
}

impl_body_responder!(Vec<u8>, Bytes::from);
impl_body_responder!(&'static [u8], Bytes::from_static);
impl_body_responder!(Bytes, |value: Bytes| value);

// -------------------- Text responders --------------------

/// Implements `ToResponse` for text response values.
///
/// The generated implementations convert the input into [`Bytes`],
/// wrap the bytes in a full response body, and set the content type to
/// `text/plain; charset=utf-8`.
///
/// The resulting body type is `FullBody`.
macro_rules! impl_string_responder {
    ($res:ty, $bytes:expr) => {
        impl ToResponse for $res {
            type Body = FullBody;

            #[inline]
            fn to_response(self) -> HttpResponse<Self::Body> {
                let bytes: Bytes = ($bytes)(self);

                response_with_content_type(full_body(bytes), "text/plain; charset=utf-8")
            }
        }
    };
}

impl_string_responder!(String, Bytes::from);

impl<'a> ToResponse for &'a str {
    type Body = FullBody;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        response_with_content_type(
            full_body(Bytes::copy_from_slice(self.as_bytes())),
            "text/plain; charset=utf-8",
        )
    }
}

impl<'a> ToResponse for Cow<'a, str> {
    type Body = FullBody;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        let bytes = match self {
            Cow::Borrowed(value) => Bytes::copy_from_slice(value.as_bytes()),
            Cow::Owned(value) => Bytes::from(value),
        };

        response_with_content_type(full_body(bytes), "text/plain; charset=utf-8")
    }
}

// -------------------- Conversions --------------------

/// Converts a mutable byte buffer into an HTTP response.
///
/// The buffer is frozen into [`Bytes`] and then converted using the
/// byte-oriented `ToResponse` implementation.
///
/// The resulting response has an `application/octet-stream` content type
/// and uses `FullBody` as its body type.
impl ToResponse for BytesMut {
    type Body = FullBody;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        response_with_content_type(full_body(self.freeze()), "application/octet-stream")
    }
}

// -------------------- Helpers --------------------

/// Builds an `OK` response with the supplied body and content type.
///
/// This helper is used by the built-in byte and text responder
/// implementations.
fn response_with_content_type<B>(body: B, content_type: &'static str) -> HttpResponse<B>
where
    B: Body<Data = Bytes, Error = UnirouteError> + Send + 'static,
{
    HttpResponse::Ok()
        .content_type(content_type)
        .message_body(body)
}

/// A full response body whose error type is `UnirouteError`.
type FullBody = MapErr<Full<Bytes>, fn(Infallible) -> UnirouteError>;

/// Creates a full body from bytes and maps its error to `UnirouteError`.
#[inline]
fn full_body(bytes: Bytes) -> FullBody {
    Full::new(bytes).map_err(UnirouteError::from as fn(Infallible) -> UnirouteError)
}

/// Creates an empty boxed response body.
#[inline]
fn empty_box_body() -> BoxBody {
    Box::pin(full_body(Bytes::new()))
}
