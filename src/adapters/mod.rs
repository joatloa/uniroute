//! Integrations with external HTTP server frameworks.
//!
//! Adapters translate framework-specific requests and responses into
//! Uniroute's backend-independent types, allowing a [`Router`](crate::Router)
//! to be used with different HTTP server implementations.
//!
//! Each adapter is available behind its corresponding Cargo feature.
//!
//! # Available adapters
//!
//! - [`actix_adapter`]: Integration with Actix Web, enabled by the `actix`
//!   feature.
//! - [`axum_adapter`]: Integration with Axum, enabled by the `axum` feature.
//! - [`rocket_adapter`]: Integration with Rocket, enabled by the `rocket`
//!   feature.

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
