//! Tests of the public API that need no server framework.

// ---------- Helpers

#[path = "../common.rs"]
mod common;
mod support;

// ---------- Tests

mod extract;
mod openapi;
mod pipeline;
mod request;
mod response;
mod routing;
mod test_utils;
