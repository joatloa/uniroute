//! Error types used throughout Uniroute.
//!
//! This module provides a common error type for failures encountered during
//! request processing, body handling, extraction, and response construction.
//! Applications can also use its variants to classify errors from custom
//! middleware and integrations.

use std::convert::Infallible;

use http::StatusCode;

// -------------------- Errors --------------------

/// The error type used throughout Uniroute.
///
/// `UnirouteError` provides a common representation for failures in request
/// processing and response construction. Built-in extractors report parsing
/// and deserialization failures as [`Extractor`](Self::Extractor), while
/// response-builder failures are retained on the resulting [`HttpResponse`](crate::HttpResponse).
/// Applications can also use the variants to classify errors from their own
/// middleware or integration code.
///
/// Errors originating from external libraries or user-defined code can be
/// stored as boxed source errors. This preserves the underlying error so
/// callers can inspect its source through the standard error interface.
///
/// # Variants
///
/// - [`Http`](Self::Http): An error from the `http` crate.
/// - [`Body`](Self::Body): An error encountered while processing an HTTP body.
/// - [`Serialization`](Self::Serialization): An error encountered while
///   serializing data.
/// - [`Deserialization`](Self::Deserialization): An error encountered while
///   deserializing data.
/// - [`User`](Self::User): An error originating from user-provided code.
/// - [`Handler`](Self::Handler): An application-defined error classified as
///   a handler failure; it is not produced automatically from `Result::Err`.
/// - [`Extractor`](Self::Extractor): An error encountered while extracting
///   a handler argument.
/// - [`Internal`](Self::Internal): An internal framework error.
///
/// # Example
///
/// ```
/// use uniroute::{Result, UnirouteError};
///
/// fn process_request() -> Result<()> {
///     Err(UnirouteError::Internal(Box::new(
///         std::io::Error::other("Something went wrong"),
///     )))
/// }
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum UnirouteError {
    /// An error originating from the `http` crate.
    ///
    /// This variant is created automatically when an `http::Error` is
    /// converted into `UnirouteError`.
    #[error("HTTP error: {0}")]
    Http(#[from] http::Error),

    /// An error encountered while reading or processing an HTTP body.
    ///
    /// The original error is retained as the source.
    #[error("body error: {0}")]
    Body(#[source] BoxError),

    /// An error encountered while serializing data.
    ///
    /// The original error is retained as the source.
    #[error("serialization error: {0}")]
    Serialization(#[source] BoxError),

    /// An error encountered while deserializing data.
    ///
    /// This variant is available for application and integration code that
    /// wants to distinguish deserialization failures. Built-in extractors
    /// currently wrap their deserialization failures in [`Extractor`](Self::Extractor).
    /// The original error is retained as the source.
    #[error("deserialization error: {0}")]
    Deserialization(#[source] BoxError),

    /// An error originating from user-provided code.
    ///
    /// This variant can be used to wrap application-specific errors.
    #[error("user error: {0}")]
    User(#[source] BoxError),

    /// An application-defined error classified as a handler failure.
    ///
    /// Built-in route handlers convert their return values through
    /// [`ToResponse`](crate::ToResponse);
    /// a handler's `Result::Err` is not automatically wrapped in this
    /// variant or propagated as a pipeline error. Use this variant when
    /// application or integration code explicitly needs this classification.
    /// The original error is retained as the source.
    #[error("handler error: {0}")]
    Handler(#[source] BoxError),

    /// An error encountered while extracting a handler argument.
    ///
    /// The client sent something that cannot be parsed or deserialized.
    /// Application data that was never registered is an
    /// [`Internal`](Self::Internal) error instead.
    #[error("extractor error: {0}")]
    Extractor(#[source] BoxError),

    /// An internal error encountered during framework processing.
    ///
    /// This variant is intended for errors that do not fit into a more
    /// specific category. The original error is retained as the source.
    #[error("internal error: {0}")]
    Internal(#[source] BoxError),
}

impl UnirouteError {
    /// The status that suits this error.
    ///
    /// | Error | Status |
    /// | --- | --- |
    /// | [`PayloadTooLarge`] | `413 Payload Too Large` |
    /// | [`Extractor`](Self::Extractor), [`Body`](Self::Body) | `400 Bad Request` |
    /// | Any other | `500 Internal Server Error` |
    ///
    /// Without an [error handler](crate::Router::on_error), the router answers
    /// errors of the client with it.
    ///
    /// ```
    /// use uniroute::{HttpResponse, Router};
    ///
    /// let router = Router::new().on_error(|error, _request| async move {
    ///     HttpResponse::build(error.status()).body(error.to_string())
    /// });
    /// ```
    pub fn status(&self) -> StatusCode {
        match self {
            _ if self.downcast_ref::<PayloadTooLarge>().is_some() => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Extractor(_) | Self::Body(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Returns the wrapped error if it is an `E`.
    ///
    /// ```
    /// use uniroute::{PayloadTooLarge, StatusCode, UnirouteError};
    ///
    /// fn status(error: &UnirouteError) -> StatusCode {
    ///     match error.downcast_ref::<PayloadTooLarge>() {
    ///         Some(_) => StatusCode::PAYLOAD_TOO_LARGE,
    ///         None => StatusCode::INTERNAL_SERVER_ERROR,
    ///     }
    /// }
    /// ```
    pub fn downcast_ref<E: std::error::Error + 'static>(&self) -> Option<&E> {
        std::error::Error::source(self)?.downcast_ref()
    }
}

// -------------------- Payload Too Large --------------------

/// The request body is larger than the router or the endpoint allows.
///
/// Reading such a body fails with [`UnirouteError::Extractor`], which wraps this
/// error. Use [`UnirouteError::downcast_ref`] to recognize it in
/// [`Router::on_error`](crate::Router::on_error). Without an error handler, the
/// router answers `413 Payload Too Large`.
///
/// See [`Router::body_limit`](crate::Router::body_limit) and
/// [`Endpoint::body_limit`](crate::Endpoint::body_limit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the request body is larger than {limit} bytes")]
pub struct PayloadTooLarge {
    limit: usize,
}

impl PayloadTooLarge {
    pub(crate) fn new(limit: usize) -> Self {
        Self { limit }
    }

    /// The limit that was exceeded, in bytes.
    pub fn limit(&self) -> usize {
        self.limit
    }
}

// -------------------- Conversions --------------------

impl From<Infallible> for UnirouteError {
    /// Converts an uninhabited value into `UnirouteError`.
    ///
    /// Since [`Infallible`] has no possible values, this conversion is
    /// exhaustive without requiring a runtime error-handling path.
    /// It allows infallible operations to participate in APIs that use
    /// `UnirouteError` as their error type.
    fn from(value: Infallible) -> Self {
        match value {}
    }
}

// -------------------- Type Aliases --------------------

/// A result type that uses [`UnirouteError`] as its error type.
///
/// This alias is useful for functions that can fail with any error
/// represented by Uniroute's central error enum.
///
/// # Example
///
/// ```
/// use uniroute::Result;
///
/// fn validate(value: &str) -> Result<()> {
///     if value.is_empty() {
///         return Err(uniroute::UnirouteError::User(
///             "Value cannot be empty".into(),
///         ));
///     }
///
///     Ok(())
/// }
/// ```
pub type Result<T> = std::result::Result<T, UnirouteError>;

/// A boxed, thread-safe error type.
///
/// This alias allows errors from different libraries and user-defined
/// code to be stored behind a common error type without requiring their
/// concrete types to be known by the caller.
///
/// The `Send + Sync` bounds allow boxed errors to be used in Uniroute's
/// thread-safe asynchronous processing pipeline.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
