//! Route registration and request routing.
//!
//! This module provides the [`Router`] API for registering endpoints and
//! configuring request processing. It also exposes [`RouteError`], which
//! describes failures that can occur during endpoint registration.
//!
//! A router stores the route table, middleware, hooks, application data, and
//! OpenAPI configuration used to process incoming requests. Cloneable routers
//! share their configuration through reference counting; builder methods use
//! copy-on-write so changes to one clone do not modify another.
//!
//! # Modules
//!
//! - `error` defines errors that can occur during route registration.
//! - `handle` implements request dispatch and execution of the middleware
//!   pipeline.
//! - `router` contains the public router API and its internal configuration.
//!
//! # Request processing
//!
//! A request is processed in the following order:
//!
//! 1. Router-level middleware executes in registration order.
//! 2. The optional on-request hook executes.
//! 3. Configured built-in OpenAPI endpoints are checked.
//! 4. The router matches the request path and HTTP method.
//! 5. Route parameters are added to the request.
//! 6. Endpoint middleware executes in registration order.
//! 7. The endpoint handler executes.
//! 8. The optional on-response hook executes after a successful handler
//!    response.
//! 9. The response travels back through endpoint middleware and then
//!    router-level middleware.
//!
//! The configured error handler receives errors propagated from the request
//! pipeline. If no error handler is configured, the error is returned to the
//! caller.
//!
//! # Example
//!
//! ```
//! use uniroute::{Endpoint, Method, Router};
//!
//! let router = Router::new()
//!     .endpoint(
//!         Endpoint::path("/health")
//!             .method(Method::GET)
//!             .handler(|| async { "OK".to_string() })
//!     )
//!     .unwrap();
//!
//! // Pass incoming requests to the router using Router::handle.
//! ```

// ---------- Handle Requests

/// Internal request dispatch and middleware-pipeline execution.
pub(crate) mod handle;

pub(crate) use handle::handle_request;

// ---------- Error

mod error;

/// Errors that can occur while registering routes.
pub use error::RouteError;

// ---------- Routes

/// The registered routes.
pub(crate) mod table;

// ---------- Reference Page

/// The built-in API reference page.
pub(crate) mod reference;

// ---------- Router

mod router;

/// Shared router configuration.
pub(crate) use router::RouterInner;

/// The application router used to configure routes and request processing.
pub use router::Router;
