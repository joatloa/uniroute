use http::{HeaderMap, HeaderValue, Response, StatusCode, Version, response::Parts};

use crate::types::BoxBody;

/// Uniroute's HTTP response wrapper.
///
/// `HttpResponse` wraps [`http::Response`] and exposes a framework-owned API
/// for working with response metadata and the response body.
///
/// The generic parameter `B` represents the response body type. It defaults
/// to [`BoxBody`](crate::types::BoxBody), allowing responses with different
/// body implementations to share a common type when needed.
///
/// The wrapper provides:
///
/// - Access to the response status, headers, HTTP version, and body.
/// - Mutable access to response metadata and the body.
/// - Methods for replacing or mapping the body while preserving response
///   metadata.
/// - Conversion to and from [`http::Response`].
///
/// Use the response builder methods on `HttpResponse` to construct a new
/// response. For example, [`HttpResponse::Ok`] creates a builder for a
/// successful response.
///
/// # Example
///
/// ```
/// use http::{HeaderValue, StatusCode, header::CONTENT_TYPE};
/// use uniroute::HttpResponse;
///
/// let mut response = HttpResponse::Ok().body("Hello, world!");
///
/// assert_eq!(response.status(), StatusCode::OK);
///
/// response.headers_mut().insert(
///     CONTENT_TYPE,
///     HeaderValue::from_static("text/plain"),
/// );
/// ```
///
/// # Custom body types
///
/// `HttpResponse` can wrap any body type. This is useful when working with
/// custom or streaming response bodies:
///
/// ```
/// use bytes::Bytes;
/// use http_body_util::Full;
/// use uniroute::HttpResponse;
///
/// let body = Full::new(Bytes::from_static(b"Hello"));
/// let response = HttpResponse::Ok().message_body(body);
/// ```
///
/// When a common body type is required across different responses, use
/// [`BoxBody`](crate::types::BoxBody) or the builder's [`body`](crate::HttpResponseBuilder::body)
/// method.
pub struct HttpResponse<B = BoxBody> {
    inner: Response<B>,
}

impl<B> HttpResponse<B> {
    /// Creates an `HttpResponse` from an existing [`http::Response`].
    ///
    /// The supplied response is wrapped without changing its status,
    /// headers, HTTP version, or body.
    ///
    /// # Example
    ///
    /// ```
    /// use http::Response;
    /// use uniroute::HttpResponse;
    ///
    /// let response = Response::builder()
    ///     .status(201)
    ///     .body("Created")
    ///     .unwrap();
    ///
    /// let response = HttpResponse::from_response(response);
    /// ```
    #[inline]
    pub fn from_response(response: Response<B>) -> Self {
        Self { inner: response }
    }

    /// Returns a shared reference to the underlying [`http::Response`].
    ///
    /// Use this method when an API from the `http` crate is needed without
    /// consuming the Uniroute wrapper.
    #[inline]
    pub fn as_http_response(&self) -> &Response<B> {
        &self.inner
    }

    /// Returns a mutable reference to the underlying [`http::Response`].
    ///
    /// This provides direct mutable access to the response status, headers,
    /// version, and body.
    #[inline]
    pub fn as_http_response_mut(&mut self) -> &mut Response<B> {
        &mut self.inner
    }

    /// Returns the response status code.
    ///
    /// # Example
    ///
    /// ```
    /// use http::StatusCode;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::NotFound().finish();
    ///
    /// assert_eq!(response.status(), StatusCode::NOT_FOUND);
    /// ```
    #[inline]
    pub fn status(&self) -> StatusCode {
        self.inner.status()
    }

    /// Returns a mutable reference to the response status code.
    ///
    /// Changes made through the returned reference update the underlying
    /// HTTP response.
    #[inline]
    pub fn status_mut(&mut self) -> &mut StatusCode {
        self.inner.status_mut()
    }

    /// Returns a shared reference to the response headers.
    ///
    /// Use the returned [`HeaderMap`] to inspect response headers.
    #[inline]
    pub fn headers(&self) -> &HeaderMap<HeaderValue> {
        self.inner.headers()
    }

    /// Returns a mutable reference to the response headers.
    ///
    /// Use the returned [`HeaderMap`] to insert, append, or remove response
    /// headers.
    ///
    /// # Example
    ///
    /// ```
    /// use http::{HeaderValue, header::CONTENT_TYPE};
    /// use uniroute::HttpResponse;
    ///
    /// let mut response = HttpResponse::Ok().finish();
    ///
    /// response.headers_mut().insert(
    ///     CONTENT_TYPE,
    ///     HeaderValue::from_static("application/json"),
    /// );
    /// ```
    #[inline]
    pub fn headers_mut(&mut self) -> &mut HeaderMap<HeaderValue> {
        self.inner.headers_mut()
    }

    /// Returns the HTTP version recorded in the response.
    ///
    /// This is response metadata; the server adapter determines how the
    /// response is ultimately transmitted.
    #[inline]
    pub fn version(&self) -> Version {
        self.inner.version()
    }

    /// Returns a mutable reference to the HTTP version.
    ///
    /// Changes made through the returned reference update the underlying
    /// response metadata.
    #[inline]
    pub fn version_mut(&mut self) -> &mut Version {
        self.inner.version_mut()
    }

    /// Returns a shared reference to the response body.
    ///
    /// The returned reference has the concrete body type `B`.
    #[inline]
    pub fn body(&self) -> &B {
        self.inner.body()
    }

    /// Returns a mutable reference to the response body.
    ///
    /// Use this method to modify the body when its concrete type supports
    /// mutation.
    #[inline]
    pub fn body_mut(&mut self) -> &mut B {
        self.inner.body_mut()
    }

    /// Replaces the response body with a value of another type.
    ///
    /// Consumes the response and returns an [`HttpResponse`] with body type
    /// `T`. The existing status, headers, and HTTP version are preserved.
    ///
    /// This method does not convert the old body into the new body. It
    /// discards the old body and installs the supplied value.
    ///
    /// # Example
    ///
    /// ```
    /// use bytes::Bytes;
    /// use http_body_util::Full;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Original body");
    ///
    /// let new_body = Full::new(Bytes::from_static(b"Replacement body"));
    /// let response = response.set_body(new_body);
    /// ```
    #[inline]
    pub fn set_body<T>(self, body: T) -> HttpResponse<T> {
        HttpResponse {
            inner: self.inner.map(|_| body),
        }
    }

    /// Consumes the response and returns its body.
    ///
    /// The response status, headers, and HTTP version are discarded.
    #[inline]
    pub fn into_body(self) -> B {
        self.inner.into_body()
    }

    /// Consumes the response and separates its metadata from its body.
    ///
    /// Returns the underlying [`http::response::Parts`] together with the
    /// body. The parts contain the response status, headers, HTTP version,
    /// and other response metadata.
    ///
    /// This is useful when an adapter needs to convert the response metadata
    /// and body separately.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello");
    /// let (parts, body) = response.into_parts();
    ///
    /// assert_eq!(parts.status, http::StatusCode::OK);
    /// ```
    #[inline]
    pub fn into_parts(self) -> (Parts, B) {
        self.inner.into_parts()
    }

    /// Consumes the wrapper and returns the underlying [`http::Response`].
    ///
    /// No response metadata or body conversion is performed.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello");
    /// let response: http::Response<_> = response.into_inner();
    /// ```
    #[inline]
    pub fn into_inner(self) -> Response<B> {
        self.inner
    }

    /// Maps the response body to another type.
    ///
    /// Consumes the response and applies `f` to its body. The returned
    /// [`HttpResponse`] uses the new body type `T`, while preserving the
    /// response status, headers, and HTTP version.
    ///
    /// This is useful for adapting body types without manually separating
    /// and reconstructing the response metadata.
    ///
    /// # Example
    ///
    /// ```
    /// use http_body_util::Empty;
    /// use bytes::Bytes;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello");
    ///
    /// let response = response.map_body(|_| Empty::<Bytes>::new());
    /// ```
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

/// Wraps an [`http::Response`] in an [`HttpResponse`].
///
/// The response metadata and body are preserved without conversion.
impl<B> From<Response<B>> for HttpResponse<B> {
    #[inline]
    fn from(response: Response<B>) -> Self {
        Self::from_response(response)
    }
}

/// Extracts the underlying [`http::Response`] from an [`HttpResponse`].
///
/// The response metadata and body are preserved without conversion.
impl<B> From<HttpResponse<B>> for Response<B> {
    #[inline]
    fn from(response: HttpResponse<B>) -> Self {
        response.into_inner()
    }
}
