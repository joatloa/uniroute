//! Tests of the server framework integrations, over real connections.
//!
//! Every adapter runs the same checks. Enable the feature of an adapter to
//! include it.

#![cfg(any(feature = "actix", feature = "axum", feature = "rocket"))]

// ---------- Helpers

#[path = "../common.rs"]
mod common;
#[macro_use]
mod support;

// ---------- Adapters

#[cfg(feature = "actix")]
mod actix;
#[cfg(feature = "axum")]
mod axum;
#[cfg(feature = "rocket")]
mod rocket;
