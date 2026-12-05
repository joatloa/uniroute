use std::borrow::Cow;

use bytes::{Bytes, BytesMut};
use http::Response;
use http_body_util::Full;

use crate::{HttpResponse, types::EitherBody};

// -------------------- ToResponse --------------------

/// Converts a value into an HTTP response.
///
/// This trait is used by Uniroute to convert handler return values into
/// [`HttpResponse`] values.
///
/// Implementations are provided for existing HTTP responses, common body
/// types, text types, and standard [`Option`] and [`Result`] wrappers.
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
/// The returned string is automatically converted into a response with
/// a `text/plain; charset=utf-8` content type.
///
/// # Custom Implementations
///
/// Implement this trait to allow custom types to be returned directly
/// from handlers.
pub trait ToResponse {
    /// The response body type produced by this conversion.
    type Body;

    /// Converts the value into an HTTP response.
    fn to_response(self) -> HttpResponse<Self::Body>;
}

// ----- Existing Responses

/// Existing Uniroute responses are returned unchanged.
impl<B> ToResponse for HttpResponse<B> {
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self
    }
}

/// Existing `http::Response` values are wrapped in [`HttpResponse`].
impl<B> ToResponse for Response<B> {
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        HttpResponse::from_response(self)
    }
}

// ----- Option

/// Converts an optional response value.
///
/// - `Some(value)` converts the contained value into a response.
/// - `None` produces a `404 Not Found` response with an empty body.
///
/// The resulting body type is [`EitherBody`], allowing both the inner
/// response body and the empty `404` body to share a single type.
impl<T> ToResponse for Option<T>
where
    T: ToResponse,
{
    type Body = EitherBody<T::Body, ()>;

    fn to_response(self) -> HttpResponse<Self::Body> {
        match self {
            Some(value) => value.to_response().map_body(EitherBody::Left),
            None => HttpResponse::NotFound().message_body(EitherBody::Right(())),
        }
    }
}

// ----- Result

/// Converts a result into an HTTP response.
///
/// - `Ok(value)` converts the contained value into a response.
/// - `Err(error)` converts the error into a response.
///
/// Both types must produce the same response body type.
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

/// Implements `ToResponse` for byte-oriented response bodies.
///
/// These types are returned with the `application/octet-stream` content type.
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

/// Implements `ToResponse` for text response bodies.
///
/// These types are returned with the `text/plain; charset=utf-8` content type
/// and use `Bytes` as their underlying HTTP body.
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

/// Converts a mutable byte buffer into a response.
///
/// The buffer is frozen into [`Bytes`] before being converted into a response.
impl ToResponse for BytesMut {
    type Body = Bytes;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self.freeze().to_response()
    }
}

// -------------------- Helpers --------------------

/// Builds a response with the supplied body and content type.
fn response_with_content_type<B>(body: B, content_type: &'static str) -> HttpResponse<B> {
    HttpResponse::Ok()
        .content_type(content_type)
        .message_body(body)
}
