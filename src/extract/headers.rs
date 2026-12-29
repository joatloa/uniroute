use std::{
    future::{Ready, ready},
    ops::Deref,
};

use http::HeaderMap;

use crate::{HttpRequest, error::UnirouteError, extract::Extract, types::Payload};

// -------------------- Headers --------------------

/// Extracts the complete HTTP header map from an incoming request.
///
/// `Headers` provides access to all headers received with the request.
/// The underlying [`HeaderMap`] is cloned during extraction, so changes
/// made to the extracted map do not modify the original request headers.
///
/// `Headers` implements [`Deref`] and [`AsRef<HeaderMap>`], allowing
/// header values to be accessed using the standard `HeaderMap` API.
///
/// # Example
///
/// ```
/// use http::header::USER_AGENT;
/// use uniroute::{Endpoint, extract::Headers};
///
/// let endpoint = Endpoint::path("/agent")
///     .handler(|headers: Headers| async move {
///         headers
///             .get(USER_AGENT)
///             .and_then(|value| value.to_str().ok())
///             .unwrap_or("Unknown user agent")
///             .to_string()
///     });
/// ```
///
/// # Notes
///
/// The extracted headers are an owned clone of the request's header map.
/// This makes it possible to retain or modify the extracted map without
/// borrowing from the request.
#[derive(Debug, Clone)]
pub struct Headers(
    /// The owned clone of the request header map.
    pub HeaderMap,
);

impl Headers {
    /// Consumes the wrapper and returns the owned clone of the request headers.
    pub fn into_inner(self) -> HeaderMap {
        self.0
    }
}

/// Provides shared access to the extracted header map.
impl Deref for Headers {
    type Target = HeaderMap;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Allows borrowing the underlying header map through [`AsRef`].
impl AsRef<HeaderMap> for Headers {
    fn as_ref(&self) -> &HeaderMap {
        &self.0
    }
}

// -------------------- Extract --------------------

/// Clones the request headers into a `Headers` value.
impl Extract for Headers {
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(Self(req.headers().clone())))
    }
}
