use bytes::Bytes;
use http::{Method, StatusCode};
use utoipa::openapi::{ExternalDocs, Schema, SecurityRequirement, Server, path::Parameter};

use crate::{
    HttpRequest, HttpResponse, Next, Payload, ToResponse,
    error::UnirouteError,
    extract::Extract,
    handler::{ErasedHandler, Handler, HandlerAdapter},
    middleware::{ErasedMiddleware, erase_middleware},
};

// -------------------- OpenAPI Metadata --------------------

/// Describes the request body of an OpenAPI operation.
///
/// This metadata is used when generating the OpenAPI documentation for
/// an endpoint.
///
/// The `content` field describes the media types accepted by the endpoint
/// and their corresponding schemas.
#[derive(Clone, Default)]
pub struct RequestBody {
    /// An optional description of the request body.
    pub description: Option<String>,

    /// Whether the request body is required.
    pub required: bool,

    /// The media types and schemas accepted by the endpoint.
    pub content: Vec<Content>,
}

/// Describes an HTTP response in an OpenAPI operation.
///
/// Each response associates an HTTP status code with a description and
/// optional content definitions.
#[derive(Clone, Default)]
pub struct Response {
    /// The HTTP status code represented by this response.
    pub status: StatusCode,

    /// A description of the response.
    pub description: String,

    /// The media types and schemas returned by the response.
    pub content: Vec<Content>,
}

/// Describes content associated with a request or response.
///
/// Each content entry represents a media type, such as `application/json`,
/// and may include an OpenAPI schema describing its structure.
#[derive(Clone, Default)]
pub struct Content {
    /// The media type of the content.
    ///
    /// For example, `application/json` or `text/plain`.
    pub content_type: String,

    /// The OpenAPI schema describing the content, if available.
    pub schema: Option<Schema>,
}

/// OpenAPI documentation metadata for an endpoint.
///
/// This structure describes an API operation independently of its
/// request handler. It provides operation information, parameters,
/// request body documentation, response definitions, and security
/// requirements.
#[derive(Clone, Default)]
pub struct OpenApiMetadata {
    /// An optional unique identifier for the operation.
    pub operation_id: Option<String>,

    /// A short summary of the operation.
    pub summary: Option<String>,

    /// A longer description of the operation.
    pub description: Option<String>,

    /// Tags used to group the operation in the generated documentation.
    pub tags: Vec<String>,

    /// Whether the operation is deprecated.
    pub deprecated: bool,

    /// Parameters accepted by the operation.
    ///
    /// Supports path, query, header, and cookie parameters.
    pub parameters: Vec<Parameter>,

    /// Optional request body documentation.
    pub request_body: Option<RequestBody>,

    /// The documented responses for the operation.
    pub responses: Vec<Response>,

    /// Security requirements for this operation.
    ///
    /// When `None`, the operation inherits document-level security.
    /// An empty list explicitly removes security requirements for this
    /// operation.
    pub security: Option<Vec<SecurityRequirement>>,

    /// Servers applicable to this operation.
    ///
    /// When omitted, the document-level servers are used.
    pub servers: Option<Vec<Server>>,

    /// Additional documentation for this operation.
    pub external_docs: Option<ExternalDocs>,
}

// -------------------- Options --------------------

/// Configuration options for an endpoint.
///
/// These options control how the endpoint is registered with the router.
#[derive(Clone, Default)]
pub struct EndpointOptions {
    /// The HTTP methods supported by the endpoint.
    ///
    /// An empty list means no methods have been explicitly configured.
    pub methods: Vec<Method>,
}

// -------------------- Endpoint --------------------

/// Defines a route and its request handler.
///
/// An endpoint associates a path with a handler, optional HTTP method
/// restrictions, and optional OpenAPI metadata.
///
/// Endpoints are typically created using [`Endpoint::path`], then
/// configured through the builder methods.
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, Method};
///
/// let endpoint = Endpoint::path("/users")
///     .method(Method::GET)
///     .handler(|| async { "List users".to_string() });
/// ```
pub struct Endpoint {
    pub(crate) path: String,
    pub(crate) handler: Option<Box<dyn ErasedHandler>>,
    pub(crate) middlewares: Vec<Box<dyn ErasedMiddleware>>,
    pub(crate) options: EndpointOptions,
    pub(crate) open_api: Option<OpenApiMetadata>,
}

impl Endpoint {
    /// Creates an endpoint for the given route path.
    ///
    /// The path is converted into a `String`. The handler and other
    /// configuration options can be supplied through the builder methods.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Endpoint;
    ///
    /// let endpoint = Endpoint::path("/users");
    /// ```
    pub fn path(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            handler: None,
            options: EndpointOptions::default(),
            middlewares: Vec::new(),
            open_api: None,
        }
    }

    /// Sets the handler that will process requests matching this endpoint.
    ///
    /// The handler can receive arguments implementing [`Extract`] and
    /// must return a value implementing [`ToResponse`].
    ///
    /// The handler is adapted into Uniroute's type-erased handler
    /// representation so endpoints can be stored and dispatched
    /// independently of their concrete handler types.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Endpoint;
    ///
    /// let endpoint = Endpoint::path("/hello")
    ///     .handler(|| async { "Hello, world!".to_string() });
    /// ```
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

    /// Restricts the endpoint to a single HTTP method.
    ///
    /// Calling this method replaces any methods previously configured
    /// through [`Endpoint::method`] or [`Endpoint::methods`].
    ///
    /// # Example
    ///
    /// ```
    /// use http::Method;
    /// use uniroute::Endpoint;
    ///
    /// let endpoint = Endpoint::path("/users")
    ///     .method(Method::POST);
    /// ```
    pub fn method(mut self, method: Method) -> Self {
        self.options.methods = vec![method];
        self
    }

    /// Restricts the endpoint to the supplied HTTP methods.
    ///
    /// Calling this method replaces any methods previously configured
    /// through [`Endpoint::method`] or [`Endpoint::methods`].
    ///
    /// # Example
    ///
    /// ```
    /// use http::Method;
    /// use uniroute::Endpoint;
    ///
    /// let endpoint = Endpoint::path("/users")
    ///     .methods([Method::GET, Method::POST]);
    /// ```
    pub fn methods(mut self, methods: impl IntoIterator<Item = Method>) -> Self {
        self.options.methods = methods.into_iter().collect();
        self
    }

    // -------------------- Middleware --------------------

    /// Registers middleware for this endpoint.
    ///
    /// Middleware runs after router middleware and route matching, but
    /// before the endpoint handler.
    ///
    /// The last registered middleware executes first.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{
    ///     Endpoint, HttpRequest, HttpResponse, Next, Payload,
    ///     UnirouteError,
    /// };
    ///
    /// async fn logger(
    ///     request: HttpRequest,
    ///     payload: Payload,
    ///     next: Next,
    /// ) -> Result<HttpResponse, UnirouteError> {
    ///     println!("Request: {}", request.path());
    ///     next.call(request, payload).await
    /// }
    ///
    /// let endpoint = Endpoint::path("/users")
    ///     .middleware(logger);
    /// ```
    pub fn middleware<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse, UnirouteError>> + 'static,
    {
        self.middlewares.push(erase_middleware(handler));
        self
    }

    // -------------------- OpenAPI --------------------

    /// Attaches OpenAPI documentation metadata to the endpoint.
    ///
    /// The supplied metadata describes the operation for API
    /// documentation generation. It does not change how the handler
    /// processes requests.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, OpenApiMetadata};
    ///
    /// let metadata = OpenApiMetadata {
    ///     summary: Some("List users".into()),
    ///     tags: vec!["Users".into()],
    ///     ..Default::default()
    /// };
    ///
    /// let endpoint = Endpoint::path("/users")
    ///     .open_api(metadata);
    /// ```
    pub fn open_api(mut self, metadata: OpenApiMetadata) -> Self {
        self.open_api = Some(metadata);
        self
    }
}
