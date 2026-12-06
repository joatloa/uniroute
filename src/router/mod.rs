//! Route registration and request routing.
//!
//! This module provides the [`Router`] API for configuring application routes,
//! middleware, hooks, application data, and OpenAPI metadata.
//!
//! A router can be converted into a [`WorkerRouter`](crate::router::WorkerRouter) for use by a server
//! worker. The worker router shares the registered route configuration while
//! owning its own worker-local application data.
//!
//! # Modules
//!
//! - `error` defines errors that can occur during route registration.
//! - `router` contains the shared router configuration and route storage.
//! - `worker` contains the worker-local router used to process requests.
//!
//! # Router lifecycle
//!
//! 1. Create a [`Router`] and register endpoints, middleware, hooks, and
//!    application data.
//! 2. Initialize a [`WorkerRouter`](crate::router::WorkerRouter) for each server worker using
//!    [`Router::worker`].
//! 3. Pass incoming requests to the worker router for processing.
//!
//! Shared application data is available across workers, while values created
//! through application-data factories are initialized separately for each
//! worker.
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
//! // Initialize a router instance for a server worker.
//! let worker = router.worker();
//! ```

// ---------- Handle Requests

pub(crate) mod handle;

pub(crate) use handle::handle_request;

// ---------- Error

mod error;

/// Errors that can occur while registering routes.
pub use error::RouteError;

// ---------- Router

mod router;

/// Internal route representation and shared router configuration.
pub(crate) use router::{RegisteredRoute, RouterInner};

/// The application router used to configure routes and request processing.
pub use router::Router;

// ---------- Worker

mod worker;

/// The worker-local router used to process incoming requests.
pub use worker::WorkerRouter;
