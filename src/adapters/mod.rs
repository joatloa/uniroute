//! Integrations with external HTTP server frameworks.
//!
//! Adapters translate framework-specific requests and responses into
//! Uniroute's backend-independent types.
//!
//! Each adapter is available behind its corresponding Cargo feature.

// ---------- Shared Bridge

#[cfg(any(feature = "axum", feature = "rocket"))]
mod bridge;

// ---------- Actix Web

/// Integration with the Actix Web framework.
///
/// Enable the `actix` Cargo feature to use this module.
#[cfg(feature = "actix")]
pub mod actix_adapter;

// ---------- Axum

/// Integration with the Axum framework.
///
/// Enable the `axum` Cargo feature to use this module.
#[cfg(feature = "axum")]
pub mod axum_adapter;

// ---------- Rocket

/// Integration with the Rocket framework.
///
/// Enable the `rocket` Cargo feature to use this module.
#[cfg(feature = "rocket")]
pub mod rocket_adapter;
