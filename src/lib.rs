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
//! middleware, extractor execution, and the selected handler. The response
//! then unwinds through endpoint and router middleware. Errors propagated by
//! the pipeline can be converted into responses by the on-error hook. Last,
//! the on-response hook sees every response, wherever it comes from.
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

pub mod adapters;
pub mod endpoint;
pub mod error;
pub mod extract;
pub mod handler;
pub mod header;
pub mod middleware;
pub mod openapi;
pub mod request;
pub mod response;
pub mod router;
pub mod test;
pub mod types;

pub(crate) mod body_limit;
pub(crate) mod utils;

// ---------- Uniroute Re-exportrs

/// Types used to define and configure endpoints.
pub use endpoint::{Endpoint, EndpointOptions};
/// Common error types and aliases.
pub use error::{BoxError, PayloadTooLarge, Result, UnirouteError};
/// Trait implemented by supported asynchronous handler functions.
pub use handler::Handler;
/// The continuation passed to middleware functions.
pub use middleware::Next;
/// OpenAPI metadata, configuration, and generation errors.
pub use openapi::{Content, OpenApiConfig, OpenApiError, OpenApiMetadata, RequestBody, Response};
/// Framework-independent representation of an incoming HTTP request and its
/// connection.
pub use request::{ConnectionInfo, HttpRequest, RequestHead};
/// Commonly used response types and conversion traits.
pub use response::{
    Cookie, CookieDuration, HttpResponse, HttpResponseBuilder, SameSite, ToResponse,
};
/// Router types and route registration errors.
pub use router::{RouteError, Router};
/// Commonly used framework types.
pub use types::{EitherBody, Extensions, OnRequest, Payload};

// ---------- External Re-exportrs

/// Re-exports Utoipa's OpenAPI types.
pub use utoipa::openapi as utoipa_openapi;
/// Commonly used OpenAPI types.
pub use utoipa::openapi::{
    Components, ExternalDocs, OpenApi as OpenApiDocument, OpenApiVersion, Required, Schema, Server,
    Tag,
    path::{Parameter as OpenApiParameter, ParameterIn},
    security::{SecurityRequirement, SecurityScheme},
};

/// Common HTTP types used throughout Uniroute.
pub use http::{HeaderMap, Method, StatusCode, Uri, Version};

/// Compiles the examples of the README and the documentation as part of `cargo test`.
#[cfg(all(doctest, feature = "actix", feature = "axum", feature = "rocket"))]
#[allow(rustdoc::invalid_codeblock_attributes)] // Docweave shows `title="..."`.
mod doctests {
    macro_rules! pages {
        ($($name:ident $path:literal)+) => {$(
            #[doc = include_str!($path)]
            struct $name;
        )+};
    }

    pages! {
        Readme "../README.md"
        FirstApi "../docs/getting-started/first-api.md"
        Errors "../docs/guides/errors.md"
        Hooks "../docs/guides/hooks.md"
        Middleware "../docs/guides/middleware.md"
        ReadingRequests "../docs/guides/reading-requests.md"
        Responses "../docs/guides/responses.md"
        Routing "../docs/guides/routing.md"
        SharedData "../docs/guides/shared-data.md"
        Testing "../docs/guides/testing.md"
        Index "../docs/index.md"
        ByHand "../docs/openapi/by-hand.md"
        Overview "../docs/openapi/overview.md"
        Utoipa "../docs/openapi/utoipa.md"
        ActixWeb "../docs/servers/actix-web.md"
        Axum "../docs/servers/axum.md"
        Rocket "../docs/servers/rocket.md"
    }
}
