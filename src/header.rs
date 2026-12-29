//! HTTP header types and conversion helpers.
//!
//! The module re-exports the header names, values, and constants from the
//! [`http`] crate. [`TryIntoHeaderPair`] is used by response builders to
//! accept convenient `(name, value)` inputs while preserving conversion
//! errors as [`UnirouteError`].

use std::error::Error;

use crate::UnirouteError;

pub use http::{HeaderName, HeaderValue, header::*};

// -------------------- Header Pairs --------------------

/// Converts a header name/value input into validated HTTP header types.
///
/// This trait is implemented for two-element tuples whose first element can
/// be converted into [`HeaderName`] and whose second element can be converted
/// into [`HeaderValue`]. It allows response builder methods such as
/// [`HttpResponseBuilder::insert_header`](crate::HttpResponseBuilder::insert_header)
/// and [`HttpResponseBuilder::append_header`](crate::HttpResponseBuilder::append_header)
/// to accept string literals as well as already-constructed header values.
///
/// Conversion failures are wrapped in [`UnirouteError::Internal`]. The
/// response builder stores that error and associates it with the response
/// when the builder is finalized.
///
/// # Example
///
/// ```
/// use uniroute::{HttpResponse, header::CONTENT_TYPE};
///
/// let response = HttpResponse::Ok()
///     .insert_header((CONTENT_TYPE, "application/json"))
///     .body(r#"{"status":"ok"}"#);
///
/// assert_eq!(response.headers()[CONTENT_TYPE], "application/json");
/// ```
pub trait TryIntoHeaderPair {
    /// Converts the supplied pair into a validated header name and value.
    ///
    /// # Errors
    ///
    /// Returns [`UnirouteError::Internal`] if either the name or value cannot
    /// be converted into a valid HTTP header component.
    fn try_into_pair(self) -> Result<(HeaderName, HeaderValue), UnirouteError>;
}

impl<N, V> TryIntoHeaderPair for (N, V)
where
    N: TryInto<HeaderName>,
    N::Error: Error + Send + Sync + 'static,
    V: TryInto<HeaderValue>,
    V::Error: Error + Send + Sync + 'static,
{
    fn try_into_pair(self) -> Result<(HeaderName, HeaderValue), UnirouteError> {
        let (name, value) = self;

        let name = name
            .try_into()
            .map_err(|error| UnirouteError::Internal(Box::new(error)))?;

        let value = value
            .try_into()
            .map_err(|error| UnirouteError::Internal(Box::new(error)))?;

        Ok((name, value))
    }
}
