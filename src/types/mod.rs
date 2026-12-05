//! Common types used throughout Uniroute.
//!
//! This module exposes shared request and response body types, request
//! extensions, and hook handler types.

// ---------- Extensions

mod extensions;

/// A type map for storing request extensions.
pub use extensions::Extensions;

// ---------- Body

mod body;

pub(crate) use body::BoxBody;

/// Request and response body types.
pub use body::{EitherBody, Payload};

// ---------- Hooks

mod hooks;

/// Types used by request and response hooks.
pub use hooks::{OnErrorHandler, OnRequest, OnRequestHandler, OnResponseHandler};
