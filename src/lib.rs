#![deny(missing_docs)]

//! Uniroute is a backend-independent HTTP routing and handler layer for Rust.
//!
//! It is designed primarily for library authors and applications that want
//! to define an HTTP API independently of the server framework that accepts
//! connections. Uniroute owns endpoint registration, request extraction,
//! middleware, hooks, and response conversion; an adapter connects that
//! pipeline to Actix Web, Axum, or Rocket. The host framework continues to
//! own its listener, runtime, and server configuration.
//!
//! This separation is useful when a library should expose one reusable HTTP
//! API without forcing downstream applications to adopt a particular server
//! framework. It is not intended to replace the host framework's complete
//! server or ecosystem.
//!
//! A [`Router`] stores routes, shared application data, middleware, hooks,
//! and OpenAPI configuration. Incoming requests are dispatched through this
//! common pipeline regardless of which supported adapter forwards them.
//!
//! # Example
//!
//! Define an endpoint independently of the server framework. An application
//! can later pass this router to one of the adapters in [`adapters`].
//!
//! ```
//! use uniroute::{Endpoint, HttpResponse, Method, Router};
//!
//! let router = Router::new()
//!     .endpoint(
//!         Endpoint::path("/health")
//!             .method(Method::GET)
//!             .handler(|| async {
//!                 HttpResponse::Ok().json(&serde_json::json!({ "status": "ok" }))
//!             }),
//!     )
//!     .unwrap();
//! ```
//!
//! # Main components
//!
//! - [`Router`] registers endpoints, stores application configuration,
//!   and dispatches incoming requests.
//! - [`Endpoint`] describes a route, its HTTP methods, handler, middleware,
//!   and optional OpenAPI metadata.
//! - [`Handler`] represents a supported asynchronous request handler.
//! - Extractors provide typed access to request metadata, application data,
//!   extensions, and request payloads.
//! - [`HttpRequest`] exposes request metadata, route parameters, extensions,
//!   and application data.
//! - [`HttpResponse`] and [`ToResponse`] provide response construction and
//!   conversion.
//! - [`Next`] allows middleware to continue request processing.
//! - [`Extensions`] stores type-indexed application and request-scoped data.
//! - [`Payload`] represents an incoming request body.
//!
//! # Request lifecycle
//!
//! Requests pass through router-level middleware, the optional on-request
//! hook, built-in OpenAPI route resolution, route matching, endpoint-level
//! middleware, extractor execution, and the selected handler. A successful
//! handler response can then pass through the on-response hook before it
//! unwinds through endpoint and router middleware. Errors propagated by the
//! pipeline can be converted into responses by the on-error hook.
//!
//! A path that does not match produces `404 Not Found`; a matching path with
//! an unsupported method produces `405 Method Not Allowed` and an `Allow`
//! header. These dispatch outcomes are ordinary responses, not pipeline
//! errors.
//!
//! # Application configuration
//!
//! A router can be configured with endpoints and their HTTP methods, shared
//! application data, router-level and endpoint-level middleware, request /
//! response / error hooks, and OpenAPI metadata. Router clones initially
//! share their configuration; builder methods use copy-on-write so a change
//! to one clone does not mutate another clone.
//!
//! # Adapters
//!
//! The [`adapters`] module contains integrations with supported HTTP server
//! frameworks. Each adapter connects a server framework to Uniroute's
//! request-processing pipeline while allowing the server framework to
//! handle its own server lifecycle and runtime configuration.
//!
//! # OpenAPI
//!
//! Uniroute supports OpenAPI document generation through `utoipa`.
//! The [`OpenApiConfig`] type configures the generated document and its
//! built-in reference and JSON routes.

pub(crate) mod body_limit;
pub(crate) mod utils;

// ---------- Adapters

/// Integrations with external HTTP server frameworks.
pub mod adapters;

// ---------- Extractors

/// Types that extract typed values from incoming requests.
pub mod extract;

// ---------- Handlers

/// Handler traits and the machinery used to invoke asynchronous handlers.
pub mod handler;

/// Trait implemented by supported asynchronous handler functions.
pub use handler::Handler;

// ---------- Requests

/// Incoming HTTP request types.
pub mod request;

/// Framework-independent representation of an incoming HTTP request and its
/// connection.
pub use request::{ConnectionInfo, HttpRequest, RequestHead};

// ---------- Responses

/// HTTP response types and response conversion utilities.
pub mod response;

/// Commonly used response types and conversion traits.
pub use response::{
    Cookie, CookieDuration, HttpResponse, HttpResponseBuilder, SameSite, ToResponse,
};

// ---------- Endpoints

/// Endpoint definitions and route configuration.
pub mod endpoint;

/// Types used to define and configure endpoints.
pub use endpoint::{Content, Endpoint, EndpointOptions, OpenApiMetadata, RequestBody, Response};

// ---------- Router

/// Route registration and request dispatch.
pub mod router;

/// Router types and route registration errors.
pub use router::{RouteError, Router};

// ---------- Types

/// Shared framework types used across requests, responses, and handlers.
pub mod types;

/// Commonly used framework types.
pub use types::{EitherBody, Extensions, OnRequest, Payload};

// ---------- Errors

/// Error types used throughout Uniroute.
pub mod error;

/// Common error types and aliases.
pub use error::{BoxError, PayloadTooLarge, Result, UnirouteError};

// ---------- OpenAPI

/// OpenAPI document configuration, validation, and generation errors.
pub mod openapi;

/// OpenAPI document configuration and generation errors.
pub use openapi::{OpenApiConfig, OpenApiError};

/// Re-exports Utoipa's OpenAPI types.
pub use utoipa::openapi as utoipa_openapi;

/// Commonly used OpenAPI types.
pub use utoipa::openapi::{
    Components, ExternalDocs, OpenApi as OpenApiDocument, OpenApiVersion, Required, Schema, Server,
    Tag,
    path::{Parameter as OpenApiParameter, ParameterIn},
    security::{SecurityRequirement, SecurityScheme},
};

// ---------- Middleware

/// Middleware types and request pipeline continuation.
pub mod middleware;

/// The continuation passed to middleware functions.
pub use middleware::Next;

// ---------- Testing

/// Utilities for exercising a [`Router`] in tests.
pub mod test;

// ---------- HTTP

/// Common HTTP types used throughout Uniroute.
pub use http::{HeaderMap, Method, StatusCode, Uri, Version};

// ---------- Header

/// Header traits and types.
pub mod header;
