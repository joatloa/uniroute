#![deny(missing_docs)]

//! Uniroute is a lightweight, backend-independent HTTP routing framework.
//!
//! It provides route registration, asynchronous request handlers, request
//! extractors, response construction, middleware hooks, and OpenAPI document
//! generation.
//!
//! The framework can be integrated with different HTTP server backends
//! through its adapters.
//!
//! # Example
//!
//! ```
//! use uniroute::{Endpoint, Router, Method};
//!
//! let router = Router::new()
//!     .endpoint(
//!         Endpoint::path("/hello")
//!             .method(Method::GET)
//!             .handler(|| async { "Hello, world!".to_string() })
//!     )
//!     .unwrap();
//! ```
//!
//! # Main components
//!
//! - [`Router`] registers routes and dispatches incoming requests.
//! - [`Endpoint`] describes a route, its HTTP methods, handler, and optional
//!   OpenAPI metadata.
//! - [`Handler`] represents an asynchronous function that handles a request.
//! - Extractors provide typed access to request data and payloads.
//! - [`HttpRequest`] exposes request metadata, route parameters, extensions,
//!   and application data.
//! - [`HttpResponse`] and [`ToResponse`] provide response construction and
//!   conversion.
//!
//! # Adapters
//!
//! The [`adapters`] module contains integrations with supported HTTP server
//! frameworks.

// ---------- Adapters

/// Integrations with external HTTP server frameworks.
pub mod adapters;

// ---------- Extractors

/// Types that extract typed values from incoming requests.
pub mod extract;

/// Commonly used request extractors.
pub use extract::{AppData, Extension, Headers, JsonBody, PathParams, QueryParams};

// ---------- Handlers

/// Handler traits and the machinery used to invoke asynchronous handlers.
pub mod handler;

/// Trait implemented by supported asynchronous handler functions.
pub use handler::Handler;

// ---------- Requests

/// Incoming HTTP request types.
pub mod request;

/// Framework-independent representation of an incoming HTTP request.
pub use request::HttpRequest;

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
pub use error::{BoxError, Result, UnirouteError};

// ---------- OpenAPI

/// OpenAPI document configuration, validation, and generation errors.
pub mod openapi;

/// OpenAPI document configuration and generation errors.
pub use openapi::{OpenApiConfig, OpenApiError};

/// OpenAPI types provided by `utoipa`.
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

// ----- HTTP

/// Common HTTP types used throughout Uniroute.
pub use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, Version, header};
