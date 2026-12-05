use bytes::Bytes;
use http::{Method, StatusCode};
use utoipa::openapi::Schema;

use crate::{
    ToResponse,
    error::UnirouteError,
    extract::Extract,
    handler::{ErasedHandler, Handler, HandlerAdapter},
};

// -------------------- OpenAPI Metadata --------------------

#[derive(Clone, Default)]
pub struct RequestBody {
    pub description: Option<String>,
    pub required: bool,
    pub content: Vec<Content>,
}

#[derive(Clone, Default)]
pub struct Response {
    pub status: StatusCode,
    pub description: String,
    pub content: Vec<Content>,
}

#[derive(Clone, Default)]
pub struct Content {
    pub content_type: String,
    pub schema: Option<Schema>,
}

#[derive(Clone, Default)]
pub struct OpenApiMetadata {
    pub operation_id: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub deprecated: bool,
    pub request_body: Option<RequestBody>,
    pub responses: Vec<Response>,
}

// -------------------- Options --------------------

#[derive(Clone, Default)]
pub struct EndpointOptions {
    pub methods: Vec<Method>,
}

// -------------------- Endpoint --------------------

pub struct Endpoint {
    pub(crate) path: String,
    pub(crate) handler: Option<Box<dyn ErasedHandler>>,
    pub(crate) options: EndpointOptions,
    pub(crate) open_api: Option<OpenApiMetadata>,
}

impl Endpoint {
    pub fn path(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            handler: None,
            options: EndpointOptions::default(),
            open_api: None,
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

    // -------------------- Options --------------------

    pub fn method(mut self, method: Method) -> Self {
        self.options.methods = vec![method];
        self
    }

    pub fn methods(mut self, methods: impl IntoIterator<Item = Method>) -> Self {
        self.options.methods = methods.into_iter().collect();
        self
    }

    // -------------------- OpenAPI --------------------

    pub fn open_api(mut self, metadata: OpenApiMetadata) -> Self {
        self.open_api = Some(metadata);
        self
    }
}
