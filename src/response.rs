use std::borrow::Cow;

use bytes::{Bytes, BytesMut};
use http::{
    Response,
    header::{CONTENT_TYPE, HeaderValue},
};

use crate::EitherBody;

pub trait ToResponse {
    type Body;

    fn to_response(self) -> Response<Self::Body>;
}

// ----- Existing Responses

impl<B> ToResponse for Response<B> {
    type Body = B;

    fn to_response(self) -> Response<Self::Body> {
        self
    }
}

// ----- Option

impl<T> ToResponse for Option<T>
where
    T: ToResponse,
{
    type Body = EitherBody<T::Body, ()>;

    fn to_response(self) -> Response<Self::Body> {
        match self {
            Some(value) => value.to_response().map(EitherBody::Left),
            None => Response::builder()
                .status(http::StatusCode::NOT_FOUND)
                .body(EitherBody::Right(()))
                .unwrap(),
        }
    }
}
// ----- Result

impl<T, E> ToResponse for Result<T, E>
where
    T: ToResponse,
    E: ToResponse<Body = T::Body>,
{
    type Body = T::Body;

    fn to_response(self) -> Response<Self::Body> {
        match self {
            Ok(value) => value.to_response(),
            Err(error) => error.to_response(),
        }
    }
}

// ----- Text

impl ToResponse for String {
    type Body = String;

    fn to_response(self) -> Response<Self::Body> {
        response_with_content_type(self, "text/plain; charset=utf-8")
    }
}

impl ToResponse for &'static str {
    type Body = &'static str;

    fn to_response(self) -> Response<Self::Body> {
        response_with_content_type(self, "text/plain; charset=utf-8")
    }
}

impl ToResponse for Cow<'static, str> {
    type Body = Cow<'static, str>;

    fn to_response(self) -> Response<Self::Body> {
        response_with_content_type(self, "text/plain; charset=utf-8")
    }
}

// ----- Bytes

impl ToResponse for Vec<u8> {
    type Body = Vec<u8>;

    fn to_response(self) -> Response<Self::Body> {
        response_with_content_type(self, "application/octet-stream")
    }
}

impl ToResponse for &'static [u8] {
    type Body = &'static [u8];

    fn to_response(self) -> Response<Self::Body> {
        response_with_content_type(self, "application/octet-stream")
    }
}

impl ToResponse for Bytes {
    type Body = Bytes;

    fn to_response(self) -> Response<Self::Body> {
        response_with_content_type(self, "application/octet-stream")
    }
}

impl ToResponse for BytesMut {
    type Body = Bytes;

    fn to_response(self) -> Response<Self::Body> {
        self.freeze().to_response()
    }
}

// -------------------- Helpers --------------------

fn response_with_content_type<B>(body: B, content_type: &'static str) -> Response<B> {
    let mut response = Response::new(body);

    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));

    response
}
