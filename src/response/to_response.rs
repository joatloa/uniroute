use std::borrow::Cow;

use bytes::{Bytes, BytesMut};
use http::Response;
use http_body_util::{Empty, Full};

use crate::{HttpResponse, types::EitherBody};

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
/// body produced by the conversion. Different implementations can therefore
/// retain their own body types rather than requiring every response to use
/// the same concrete body.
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
/// to determine the response:
///
/// ```
/// use uniroute::Endpoint;
///
/// let endpoint = Endpoint::path("/operation")
///     .handler(|| async {
///         Ok::<_, String>("Operation completed".to_string())
///     });
/// ```
///
/// Both branches must produce the same body type. This requirement allows
/// the returned response to have a single statically known body type.
///
/// # Custom implementations
///
/// Implement this trait for application-specific types when they should
/// be returned directly from handlers.
///
/// ```
/// use bytes::Bytes;
/// use http_body_util::Full;
/// use uniroute::{HttpResponse, ToResponse};
///
/// struct Accepted;
///
/// impl ToResponse for Accepted {
///     type Body = Full<Bytes>;
///
///     fn to_response(self) -> HttpResponse<Self::Body> {
///         HttpResponse::Accepted()
///             .message_body(Full::new(Bytes::from_static(b"Accepted")))
///     }
/// }
/// ```
pub trait ToResponse {
    /// The concrete HTTP body type produced by this conversion.
    ///
    /// This type is preserved by the conversion. It does not have to be
    /// [`BoxBody`](crate::types::BoxBody), although handlers that are erased
    /// into Uniroute's handler representation must satisfy the body bounds
    /// required by that representation.
    type Body;

    /// Converts the value into an HTTP response.
    ///
    /// Implementations determine the response status, headers, and body
    /// appropriate for the value being converted.
    fn to_response(self) -> HttpResponse<Self::Body>;
}

// ----- Existing Responses

/// Returns an existing Uniroute response unchanged.
///
/// This implementation preserves the response's status, headers, HTTP
/// version, and body type.
impl<B> ToResponse for HttpResponse<B> {
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self
    }
}

/// Wraps an existing [`http::Response`] in [`HttpResponse`].
///
/// The response's metadata and body are preserved without conversion.
impl<B> ToResponse for Response<B> {
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        HttpResponse::from_response(self)
    }
}

// ----- Option

/// Converts an optional response value into an HTTP response.
///
/// - `Some(value)` converts the contained value using its [`ToResponse`]
///   implementation.
/// - `None` produces a `404 Not Found` response with an empty body.
///
/// The associated body type is [`EitherBody`], which can represent either
/// the inner response body or the empty body used for the `404` response.
///
/// This allows both branches to produce one statically known response body
/// type even though they originate from different body types.
impl<T> ToResponse for Option<T>
where
    T: ToResponse,
{
    type Body = EitherBody<T::Body, Empty<Bytes>>;

    fn to_response(self) -> HttpResponse<Self::Body> {
        match self {
            Some(value) => value.to_response().map_body(EitherBody::Left),
            None => HttpResponse::NotFound().message_body(EitherBody::Right(Empty::new())),
        }
    }
}

// ----- Result

/// Converts a result into an HTTP response.
///
/// - `Ok(value)` converts the contained value using its [`ToResponse`]
///   implementation.
/// - `Err(error)` converts the error using its [`ToResponse`]
///   implementation.
///
/// Both branches must produce the same associated body type. This ensures
/// that the resulting response has one concrete body type regardless of
/// whether the result is successful or contains an error.
///
/// This implementation does not assign a status code based on whether
/// the value is `Ok` or `Err`. The status and other response metadata are
/// determined by the respective `ToResponse` implementations.
impl<T, E> ToResponse for Result<T, E>
where
    T: ToResponse,
    E: ToResponse<Body = T::Body>,
{
    type Body = T::Body;

    fn to_response(self) -> HttpResponse<Self::Body> {
        match self {
            Ok(value) => value.to_response(),
            Err(error) => error.to_response(),
        }
    }
}

// ----- Body Responders

/// Implements `ToResponse` for byte-oriented response values.
///
/// The generated implementations return the supplied byte data as the
/// response body and set the content type to `application/octet-stream`.
///
/// The body type is preserved as the original input type.
macro_rules! impl_body_responder {
    ($res:ty) => {
        impl ToResponse for $res {
            type Body = Self;

            #[inline]
            fn to_response(self) -> HttpResponse<Self::Body> {
                response_with_content_type(self, "application/octet-stream")
            }
        }
    };
}

impl_body_responder!(Vec<u8>);
impl_body_responder!(&'static [u8]);
impl_body_responder!(Bytes);

// ----- Text Responders

/// Implements `ToResponse` for text response values.
///
/// The generated implementations convert the input into [`Bytes`],
/// wrap the bytes in [`Full`], and set the content type to
/// `text/plain; charset=utf-8`.
///
/// The resulting body type is `Full<Bytes>`.
macro_rules! impl_string_responder {
    ($res:ty, $bytes:expr) => {
        impl ToResponse for $res {
            type Body = Full<Bytes>;

            #[inline]
            fn to_response(self) -> HttpResponse<Self::Body> {
                let body: Bytes = ($bytes)(self);

                response_with_content_type(Full::new(body), "text/plain; charset=utf-8")
            }
        }
    };
}

impl_string_responder!(String, Bytes::from);
impl_string_responder!(&'static str, |value: &'static str| Bytes::from_static(
    value.as_bytes()
));
impl_string_responder!(Cow<'static, str>, |value: Cow<'static, str>| match value {
    Cow::Borrowed(value) => Bytes::from_static(value.as_bytes()),
    Cow::Owned(value) => Bytes::from(value),
});

// ----- Conversions

/// Converts a mutable byte buffer into an HTTP response.
///
/// The buffer is frozen into [`Bytes`] and then converted using the
/// byte-oriented `ToResponse` implementation.
///
/// The resulting response has an `application/octet-stream` content type
/// and uses `Bytes` as its body type.
impl ToResponse for BytesMut {
    type Body = Bytes;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self.freeze().to_response()
    }
}

// -------------------- Helpers --------------------

/// Builds an `OK` response with the supplied body and content type.
///
/// This helper is used by the built-in byte and text responder
/// implementations.
fn response_with_content_type<B>(body: B, content_type: &'static str) -> HttpResponse<B> {
    HttpResponse::Ok()
        .content_type(content_type)
        .message_body(body)
}
