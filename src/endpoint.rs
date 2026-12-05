use bytes::Bytes;
use http::Method;

use crate::{
    ToResponse,
    error::UnirouteError,
    extract::Extract,
    handler::{ErasedHandler, Handler, HandlerAdapter},
};

// ----- Options

#[derive(Clone)]
pub struct EndpointOptions {
    pub method: Method,
}

impl Default for EndpointOptions {
    fn default() -> Self {
        Self {
            method: Method::GET,
        }
    }
}

// ----- Endpoint

pub struct Endpoint {
    pub(crate) path: String,
    pub(crate) handler: Option<Box<dyn ErasedHandler>>,
    pub(crate) options: EndpointOptions,
}

impl Endpoint {
    pub fn path(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            handler: None,
            options: EndpointOptions::default(),
        }
    }

    pub fn handler<F, Args, R>(mut self, handler: F) -> Self
    where
        F: Handler<Args, Output = R> + Send + Sync,
        Args: Extract + 'static,
        Args::Error: Into<UnirouteError>,
        R: ToResponse + 'static,
        R::Body: http_body::Body<Data = Bytes> + 'static,
        <R::Body as http_body::Body>::Error: Into<UnirouteError>,
    {
        self.handler = Some(Box::new(HandlerAdapter::<F, Args>::new(handler)));
        self
    }

    // ----- Options
    pub fn method(mut self, method: Method) -> Self {
        self.options.method = method;
        self
    }
}
