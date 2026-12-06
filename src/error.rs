use std::convert::Infallible;

/// The error type used throughout Uniroute.
///
/// This enum represents errors that can occur while building HTTP
/// responses, processing request and response bodies, serializing or
/// deserializing data, executing handlers, and extracting handler arguments.
///
/// Errors originating from other libraries or user-defined code can be
/// stored as boxed source errors.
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
pub enum UnirouteError {
    /// An error originating from the `http` crate.
    ///
    /// This variant is automatically created when an `http::Error`
    /// is converted into `UnirouteError`.
    #[error("HTTP error: {0}")]
    Http(#[from] http::Error),

    /// An error encountered while reading or processing an HTTP body.
    #[error("body error: {0}")]
    Body(#[source] BoxError),

    /// An error encountered while serializing data.
    #[error("serialization error: {0}")]
    Serialization(#[source] BoxError),

    /// An error encountered while deserializing data.
    #[error("deserialization error: {0}")]
    Deserialization(#[source] BoxError),

    /// An error originating from user-provided code.
    #[error("user error: {0}")]
    User(#[source] BoxError),

    /// An error encountered while executing a request handler.
    #[error("handler error: {0}")]
    Handler(#[source] BoxError),

    /// An error encountered while extracting a handler argument.
    #[error("extractor error: {0}")]
    Extractor(#[source] BoxError),

    /// An error indicating that worker execution is disabled for this router.
    #[error("worker execution is disabled for this router")]
    WorkerExecutionDisabled,

    /// An internal error encountered during framework processing.
    #[error("internal error: {0}")]
    Internal(#[source] BoxError),
}

impl From<Infallible> for UnirouteError {
    /// Converts an uninhabited value into `UnirouteError`.
    ///
    /// This conversion is exhaustive because `Infallible` has no possible
    /// values. It allows infallible operations to participate in APIs
    /// that use `UnirouteError` as their error type.
    fn from(value: Infallible) -> Self {
        match value {}
    }
}

/// A result type that uses [`UnirouteError`] as its error type.
///
/// This alias is useful for functions that can fail with any error
/// represented by Uniroute's central error enum.
pub type Result<T> = std::result::Result<T, UnirouteError>;

/// A boxed, thread-safe error type.
///
/// This alias allows errors from different libraries and user-defined
/// code to be stored behind a common error type.
///
/// The `Send + Sync` bounds allow boxed errors to be used in contexts
/// where values may cross thread boundaries.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
