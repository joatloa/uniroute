use std::{
    future::{Ready, ready},
    ops::Deref,
};

use http::HeaderMap;

use crate::{HttpRequest, error::UnirouteError, extract::Extract, types::Payload};

/// Extracts the HTTP headers from an incoming request.
///
/// `Headers` provides access to the request's complete header map.
///
/// The header map is cloned during extraction. Modifying the extracted
/// headers does not modify the original request headers.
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
#[derive(Debug, Clone)]
pub struct Headers(pub HeaderMap);

impl Deref for Headers {
    type Target = HeaderMap;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<HeaderMap> for Headers {
    fn as_ref(&self) -> &HeaderMap {
        &self.0
    }
}

// ----- Extract

impl Extract for Headers {
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(Self(req.headers().clone())))
    }
}
