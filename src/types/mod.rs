//! Common types used throughout Uniroute.
//!
//! This module exposes shared request and response body types, the
//! type-based [`Extensions`] map, and handler types used by request,
//! response, and error hooks.

// ---------- Extensions

mod extensions;

/// A type map for storing request and application extensions.
///
/// Values are stored by concrete Rust type and shared through `Arc`.
pub use extensions::Extensions;

// ---------- Body

mod body;

/// Request and response body types.
///
/// Includes [`Payload`] for incoming request bodies, [`BoxBody`] for
/// type-erased response bodies, and [`EitherBody`] for representing one
/// of two possible body types.
pub use body::{BoxBody, EitherBody, Payload};

// ---------- Hooks

mod hooks;

/// Types used by request, response, and error hooks.
///
/// Includes the hook handler aliases and [`OnRequest`], which represents
/// the outcome of an on-request hook.
pub use hooks::{OnErrorHandler, OnRequest, OnRequestHandler, OnResponseHandler};
