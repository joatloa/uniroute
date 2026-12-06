//! HTTP response types and conversion utilities.
//!
//! This module provides Uniroute's response abstraction, response builder,
//! cookie re-exports, and [`ToResponse`] trait.
//!
//! The response API is built around [`HttpResponse`], which wraps
//! [`http::Response`] and provides access to its status, headers, version,
//! and body.
//!
//! [`HttpResponseBuilder`] provides a chainable interface for constructing
//! responses. It supports byte bodies, custom HTTP bodies, streaming bodies,
//! JSON serialization, and cookies.
//!
//! The [`ToResponse`] trait converts handler return values into
//! [`HttpResponse`] values. It is implemented for common response types,
//! text and byte values, and standard [`Option`] and [`Result`] wrappers.
//!
//! # Modules
//!
//! - [`builder`] contains the response builder and status shortcuts.
//! - [`response`] contains the `HttpResponse` wrapper.
//! - [`to_response`] contains the `ToResponse` conversion trait.
//! - [`cookie`] re-exports cookie-related types.
//!
//! # Examples
//!
//! Build a response directly:
//!
//! ```
//! use uniroute::HttpResponse;
//!
//! let response = HttpResponse::Created()
//!     .content_type("text/plain")
//!     .body("Resource created");
//! ```
//!
//! Return a value from a handler and let Uniroute convert it:
//!
//! ```
//! use uniroute::Endpoint;
//!
//! let endpoint = Endpoint::path("/hello")
//!     .handler(|| async { "Hello, world!".to_string() });
//! ```
//!
//! Return an optional value to produce either a successful response or
//! a `404 Not Found` response:
//!
//! ```
//! use uniroute::Endpoint;
//!
//! async fn find_user(id: u64) -> Option<String> {
//!     (id == 42).then(|| "Alice".to_string())
//! }
//!
//! let endpoint = Endpoint::path("/users/{id}")
//!     .handler(|| async { Some("Alice".to_string()) });
//! ```
//!
//! # Response body types
//!
//! `HttpResponse` is generic over its body type. Its default body type is
//! [`BoxBody`](crate::types::BoxBody), which allows different body
//! implementations to be represented by a common type.
//!
//! The builder's [`body`](HttpResponseBuilder::body) method uses this
//! default boxed body type. In contrast, [`message_body`](HttpResponseBuilder::message_body)
//! and [`streaming`](HttpResponseBuilder::streaming) preserve the concrete
//! body type supplied by the caller.

// ---------- Cookie

/// Cookie types and utilities re-exported from the `cookie` crate.
mod cookie;

/// A cookie that can be added to an HTTP response.
pub use cookie::{Cookie, CookieDuration, SameSite};

// ---------- Builder

/// Response builder and status-specific builder shortcuts.
mod builder;

/// A chainable builder for configuring HTTP responses.
///
/// The builder is created using status shortcuts on [`HttpResponse`].
pub use builder::HttpResponseBuilder;

// ---------- Response

/// Uniroute's HTTP response wrapper and body access API.
mod response;

/// An HTTP response wrapper around [`http::Response`].
///
/// The generic parameter represents the response body type and defaults
/// to [`BoxBody`](crate::types::BoxBody).
pub use response::HttpResponse;

// ---------- To Response

/// Conversion of handler return values into HTTP responses.
mod to_response;

/// Converts handler return values into [`HttpResponse`] values.
pub use to_response::ToResponse;
