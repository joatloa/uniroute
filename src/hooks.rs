use std::pin::Pin;

use http::{HeaderMap, Method, Response, Uri, Version};

use crate::{BoxBody, BoxError, Request};

pub type HookFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, BoxError>> + 'a>>;

// -----

pub enum OnRequest {
    Request(Request),
    Response(Response<BoxBody>),
}

pub type OnRequestHandler = Box<dyn Fn(Request) -> HookFuture<'static, OnRequest> + Send + Sync>;

pub struct RequestInfo {
    pub method: Method,
    pub uri: Uri,
    pub version: Version,
    pub headers: HeaderMap,
}

pub type OnResponseHandler = Box<
    dyn Fn(Response<BoxBody>, RequestInfo) -> HookFuture<'static, Response<BoxBody>> + Send + Sync,
>;
