use http::{HeaderMap, HeaderValue, Response, StatusCode, Version, response::Parts};

use crate::types::BoxBody;

/// Uniroute's HTTP response.
///
/// Wraps [`http::Response`] while providing a framework-owned API.
///
/// The generic parameter represents the response body type and defaults to
/// [`BoxBody`](crate::types::BoxBody). This allows responses with different
/// body implementations to be used throughout the framework while retaining
/// access to the underlying HTTP response.
///
/// # Example
///
/// ```
/// use uniroute::HttpResponse;
///
/// let mut response = HttpResponse::Ok().body("Hello, world!");
///
/// assert_eq!(response.status(), http::StatusCode::OK);
///
/// response.headers_mut().insert(
///     http::header::CONTENT_TYPE,
///     http::HeaderValue::from_static("text/plain"),
/// );
/// ```
pub struct HttpResponse<B = BoxBody> {
    inner: Response<B>,
}

impl<B> HttpResponse<B> {
    /// Creates a response from an existing [`http::Response`].
    #[inline]
    pub fn from_response(response: Response<B>) -> Self {
        Self { inner: response }
    }

    /// Returns a reference to the underlying HTTP response.
    #[inline]
    pub fn as_http_response(&self) -> &Response<B> {
        &self.inner
    }

    /// Returns a mutable reference to the underlying HTTP response.
    #[inline]
    pub fn as_http_response_mut(&mut self) -> &mut Response<B> {
        &mut self.inner
    }

    /// Returns the response status.
    #[inline]
    pub fn status(&self) -> StatusCode {
        self.inner.status()
    }

    /// Returns a mutable reference to the response status.
    #[inline]
    pub fn status_mut(&mut self) -> &mut StatusCode {
        self.inner.status_mut()
    }

    /// Returns a reference to the response headers.
    #[inline]
    pub fn headers(&self) -> &HeaderMap<HeaderValue> {
        self.inner.headers()
    }

    /// Returns a mutable reference to the response headers.
    #[inline]
    pub fn headers_mut(&mut self) -> &mut HeaderMap<HeaderValue> {
        self.inner.headers_mut()
    }

    /// Returns the HTTP version.
    #[inline]
    pub fn version(&self) -> Version {
        self.inner.version()
    }

    /// Returns a mutable reference to the HTTP version.
    #[inline]
    pub fn version_mut(&mut self) -> &mut Version {
        self.inner.version_mut()
    }

    /// Returns a reference to the response body.
    #[inline]
    pub fn body(&self) -> &B {
        self.inner.body()
    }

    /// Returns a mutable reference to the response body.
    #[inline]
    pub fn body_mut(&mut self) -> &mut B {
        self.inner.body_mut()
    }

    /// Replaces the response body with a new body.
    ///
    /// Consumes the response and returns a response with the new body type.
    /// The existing response status, headers, and HTTP version are preserved.
    #[inline]
    pub fn set_body<T>(self, body: T) -> HttpResponse<T> {
        HttpResponse {
            inner: self.inner.map(|_| body),
        }
    }

    /// Consumes the response and returns its parts and body.
    ///
    /// The returned parts contain the response status, headers, HTTP version,
    /// and any other response metadata.
    #[inline]
    pub fn into_parts(self) -> (Parts, B) {
        self.inner.into_parts()
    }

    /// Consumes the wrapper and returns the underlying HTTP response.
    #[inline]
    pub fn into_inner(self) -> Response<B> {
        self.inner
    }

    /// Maps the response body to another type.
    ///
    /// Consumes the response and applies the supplied function to its body.
    /// The response metadata is preserved.
    #[inline]
    pub fn map_body<T, F>(self, f: F) -> HttpResponse<T>
    where
        F: FnOnce(B) -> T,
    {
        HttpResponse {
            inner: self.inner.map(f),
        }
    }
}

impl<B> From<Response<B>> for HttpResponse<B> {
    #[inline]
    fn from(response: Response<B>) -> Self {
        Self::from_response(response)
    }
}

impl<B> From<HttpResponse<B>> for Response<B> {
    #[inline]
    fn from(response: HttpResponse<B>) -> Self {
        response.into_inner()
    }
}
