use std::convert::Infallible;

#[derive(Debug, thiserror::Error)]
pub enum UnirouteError {
    #[error("HTTP error: {0}")]
    Http(#[from] http::Error),

    #[error("body error: {0}")]
    Body(#[source] BoxError),

    #[error("serialization error: {0}")]
    Serialization(#[source] BoxError),

    #[error("deserialization error: {0}")]
    Deserialization(#[source] BoxError),

    #[error("user error: {0}")]
    User(#[source] BoxError),

    #[error("handler error: {0}")]
    Handler(#[source] BoxError),

    #[error("extractor error: {0}")]
    Extractor(#[source] BoxError),

    #[error("internal error: {0}")]
    Internal(#[source] BoxError),
}

impl From<Infallible> for UnirouteError {
    fn from(value: Infallible) -> Self {
        match value {}
    }
}

pub type Result<T> = std::result::Result<T, UnirouteError>;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
