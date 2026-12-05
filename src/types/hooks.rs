use std::future::Future;
use std::pin::Pin;

use crate::HttpResponse;
use crate::error::UnirouteError;
use crate::request::HttpRequest;
use crate::types::{BoxBody, Payload};

pub(crate) type HookFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, UnirouteError>> + 'a>>;

// -------------------- On Request --------------------

pub enum OnRequest {
    Request {
        request: HttpRequest,
        payload: Payload,
    },
    Response(HttpResponse<BoxBody>),
}

pub type OnRequestHandler =
    Box<dyn Fn(HttpRequest, Payload) -> HookFuture<'static, OnRequest> + Send + Sync>;

// -------------------- On Response --------------------

pub type OnResponseHandler = Box<
    dyn Fn(HttpResponse<BoxBody>, HttpRequest) -> HookFuture<'static, HttpResponse<BoxBody>>
        + Send
        + Sync,
>;
