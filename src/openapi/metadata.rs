//! Manually written documentation of an operation.

use http::StatusCode;
use utoipa::openapi::{ExternalDocs, Schema, SecurityRequirement, Server, path::Parameter};

// -------------------- Request and Response --------------------

/// Describes the request body of an OpenAPI operation.
///
/// This is documentation metadata only; it does not change how Uniroute
/// extracts or validates the actual request body. Use [`crate::extract::Json`]
/// or another extractor to parse request data at runtime.
#[derive(Clone, Default)]
pub struct RequestBody {
    /// An optional human-readable explanation of the request body.
    pub description: Option<String>,

    /// Whether clients must send a request body for this operation.
    pub required: bool,

    /// The accepted media types and optional schemas for the request body.
    ///
    /// Each entry becomes an OpenAPI media-type definition.
    pub content: Vec<Content>,
}

/// Describes an HTTP response in an OpenAPI operation.
///
/// This structure contributes to the generated OpenAPI document; it does
/// not construct the runtime response returned by a handler.
#[derive(Clone, Default)]
pub struct Response {
    /// The HTTP status code documented for this response.
    pub status: StatusCode,

    /// A concise explanation of the response represented by `status`.
    pub description: String,

    /// The media types and optional schemas returned with this response.
    pub content: Vec<Content>,
}

/// Describes one media type associated with an OpenAPI request or response.
#[derive(Clone, Default)]
pub struct Content {
    /// The media type, such as `application/json` or `text/plain`.
    pub content_type: String,

    /// The OpenAPI schema describing this media type, when one is available.
    ///
    /// Leave this as `None` when the document should advertise the media type
    /// without an associated schema.
    pub schema: Option<Schema>,
}

// -------------------- Operation --------------------

/// OpenAPI documentation metadata for a registered endpoint operation.
///
/// Attach this value with [`Endpoint::open_api`](crate::Endpoint::open_api). It describes the operation
/// in the generated OpenAPI document but does not alter runtime routing,
/// extraction, authentication, or response behavior. For path templates such
/// as `/users/{id}`, include a path parameter with the same name in
/// `parameters`; generation validates that every template parameter is
/// documented. A catch-all parameter such as `{*path}` is named `path`.
#[derive(Clone, Default)]
pub struct OpenApiMetadata {
    /// An optional operation identifier that must be unique in the document.
    pub operation_id: Option<String>,

    /// A short, display-friendly summary of the operation.
    pub summary: Option<String>,

    /// A longer explanation of the operation's behavior.
    pub description: Option<String>,

    /// Tags used to group this operation in API reference tools.
    pub tags: Vec<String>,

    /// Whether clients should treat this operation as deprecated.
    pub deprecated: bool,

    /// Parameters accepted by the operation, including path, query, header,
    /// and cookie parameters. Each `(name, location)` pair must be unique.
    pub parameters: Vec<Parameter>,

    /// Optional documentation for the request body. This does not install a
    /// body extractor or enforce the documented schema at runtime.
    pub request_body: Option<RequestBody>,

    /// Documented responses. Each status code may appear only once.
    ///
    /// When empty, generation emits a default `200` response with the
    /// description `Success`.
    pub responses: Vec<Response>,

    /// Security requirements for this operation. When `Some`, these override
    /// the document-level security requirements for the operation.
    pub security: Option<Vec<SecurityRequirement>>,

    /// Servers applicable to this operation, overriding document-level
    /// servers for this operation when supplied.
    pub servers: Option<Vec<Server>>,

    /// External documentation associated with this operation.
    pub external_docs: Option<ExternalDocs>,
}
