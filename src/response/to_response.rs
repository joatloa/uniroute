use std::borrow::Cow;

use bytes::{Bytes, BytesMut};
use http::Response;

use crate::{HttpResponse, types::EitherBody};

// -------------------- ToResponse --------------------

pub trait ToResponse {
    type Body;

    fn to_response(self) -> HttpResponse<Self::Body>;
}

// ----- Existing Responses

impl<B> ToResponse for HttpResponse<B> {
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self
    }
}

impl<B> ToResponse for Response<B> {
    type Body = B;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        HttpResponse::from_response(self)
    }
}

// ----- Option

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

macro_rules! impl_string_responder {
    ($res:ty) => {
        impl ToResponse for $res {
            type Body = Self;

            #[inline]
            fn to_response(self) -> HttpResponse<Self::Body> {
                response_with_content_type(self, "text/plain; charset=utf-8")
            }
        }
    };
}

impl_string_responder!(String);
impl_string_responder!(&'static str);
impl_string_responder!(Cow<'static, str>);

// ----- Conversions

impl ToResponse for BytesMut {
    type Body = Bytes;

    #[inline]
    fn to_response(self) -> HttpResponse<Self::Body> {
        self.freeze().to_response()
    }
}

// -------------------- Helpers --------------------

fn response_with_content_type<B>(body: B, content_type: &'static str) -> HttpResponse<B> {
    HttpResponse::Ok()
        .content_type(content_type)
        .message_body(body)
}
