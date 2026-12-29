//! Uniroute's HTTP response wrapper and body access API.

use bytes::Bytes;
use http::{
    HeaderMap, HeaderValue, Response, StatusCode, Version, header::SET_COOKIE, response::Parts,
};
use http_body_util::{BodyExt, Full};

use crate::{UnirouteError, types::BoxBody};

// -------------------- Response --------------------

/// Uniroute's HTTP response wrapper.
///
/// `HttpResponse` wraps [`http::Response`] and retains an optional originating
/// error alongside it.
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
///   metadata and the originating error.
/// - Access to an optional error associated with the response.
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
/// assert!(response.error().is_none());
///
/// response.headers_mut().insert(
///     CONTENT_TYPE,
///     HeaderValue::from_static("text/plain"),
/// );
/// ```
///
/// # Custom body types
///
/// `HttpResponse` can wrap any body type whose data is [`Bytes`] and whose
/// error can be converted into [`UnirouteError`]. This is useful when working
/// with custom or streaming response bodies:
///
/// ```
/// use bytes::Bytes;
/// use http_body_util::{BodyExt, Full};
/// use uniroute::{HttpResponse, UnirouteError};
///
/// let body = Full::new(Bytes::from("Hello"))
///     .map_err(UnirouteError::from);
///
/// let response = HttpResponse::Ok().message_body(body);
/// ```
///
/// # Splitting the response
///
/// Use [`into_parts`](HttpResponse::into_parts) to separate the response
/// metadata from its body. The metadata remains available as an
/// `HttpResponse<()>`:
///
/// ```
/// use http_body_util::BodyExt;
/// use uniroute::HttpResponse;
///
/// # async fn example() {
/// let response = HttpResponse::Ok().body("Hello");
/// let (head, body) = response.into_parts();
///
/// assert_eq!(head.status(), http::StatusCode::OK);
///
/// let body = body.collect().await.unwrap().to_bytes();
/// assert_eq!(body, "Hello");
/// # }
/// ```
///
/// When a common body type is required across different responses, use
/// [`BoxBody`](crate::types::BoxBody) or the builder's
/// [`body`](crate::HttpResponseBuilder::body) method.
pub struct HttpResponse<B = BoxBody> {
    res: Response<B>,
    error: Option<UnirouteError>,
}

impl HttpResponse<BoxBody> {
    // ----- Construction
    /// Constructs a response with the given status code and an empty body.
    ///
    /// The response is initialized without an associated error.
    ///
    /// # Examples
    ///
    /// ```
    /// use http::StatusCode;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::new(StatusCode::CREATED);
    ///
    /// assert_eq!(response.status(), StatusCode::CREATED);
    /// assert!(response.error().is_none());
    /// ```
    #[inline]
    pub fn new(status: StatusCode) -> Self {
        let body = Full::new(Bytes::new()).map_err(UnirouteError::from);

        let mut res = Response::new(Box::pin(body) as BoxBody);
        *res.status_mut() = status;

        Self { res, error: None }
    }

    /// Creates an error response.
    ///
    /// The supplied error is retained by the response and can be retrieved
    /// using [`error`](Self::error).
    ///
    /// The response uses `500 Internal Server Error` and an empty body.
    /// Applications, middleware, and custom adapters can inspect the original
    /// error before converting the response to a framework-specific type.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use uniroute::{HttpResponse, UnirouteError};
    ///
    /// let error = UnirouteError::Internal(Box::new(
    ///     io::Error::other("Something went wrong"),
    /// ));
    ///
    /// let response = HttpResponse::from_error(error);
    ///
    /// assert_eq!(
    ///     response.status(),
    ///     http::StatusCode::INTERNAL_SERVER_ERROR,
    /// );
    /// assert!(response.error().is_some());
    /// ```
    #[inline]
    pub fn from_error(error: impl Into<UnirouteError>) -> Self {
        let mut response = Self::new(StatusCode::INTERNAL_SERVER_ERROR);
        response.error = Some(error.into());
        response
    }
}

impl<B> HttpResponse<B> {
    /// Creates an `HttpResponse` from an existing [`http::Response`].
    ///
    /// The supplied response is wrapped without changing its status,
    /// headers, HTTP version, or body. The originating error is initialized
    /// to `None`.
    ///
    /// # Examples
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
    ///
    /// assert_eq!(response.status(), http::StatusCode::CREATED);
    /// assert!(response.error().is_none());
    /// ```
    #[inline]
    pub fn from_response(res: Response<B>) -> Self {
        Self { res, error: None }
    }

    /// Creates an `HttpResponse` from an existing [`http::Response`] and
    /// associates an originating error with it.
    ///
    /// The supplied response metadata and body are preserved. The error is
    /// available through [`error`](Self::error).
    ///
    /// This is useful when a response is constructed successfully but an
    /// error occurred during the process of building it.
    #[inline]
    pub fn from_response_with_error(res: Response<B>, error: impl Into<UnirouteError>) -> Self {
        Self {
            res,
            error: Some(error.into()),
        }
    }

    /// Returns a shared reference to the underlying [`http::Response`].
    ///
    /// Use this method when an API from the `http` crate is needed without
    /// consuming the Uniroute wrapper.
    #[inline]
    pub fn as_http_response(&self) -> &Response<B> {
        &self.res
    }

    /// Returns a mutable reference to the underlying [`http::Response`].
    ///
    /// This provides direct mutable access to the response status, headers,
    /// version, and body.
    #[inline]
    pub fn as_http_response_mut(&mut self) -> &mut Response<B> {
        &mut self.res
    }

    // ----- Error
    /// Returns the originating error associated with this response.
    ///
    /// Returns `None` when the response was created without an error.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use uniroute::{HttpResponse, UnirouteError};
    ///
    /// let error = UnirouteError::Internal(Box::new(
    ///     io::Error::other("Something went wrong"),
    /// ));
    ///
    /// let response = HttpResponse::from_error(error);
    ///
    /// assert!(response.error().is_some());
    /// ```
    #[inline]
    pub fn error(&self) -> Option<&UnirouteError> {
        self.error.as_ref()
    }

    // ----- Head
    /// Returns the response status code.
    ///
    /// # Examples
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
        self.res.status()
    }

    /// Returns a mutable reference to the response status code.
    ///
    /// Changes made through the returned reference update the underlying
    /// HTTP response.
    #[inline]
    pub fn status_mut(&mut self) -> &mut StatusCode {
        self.res.status_mut()
    }

    /// Returns a shared reference to the response headers.
    ///
    /// Use the returned [`HeaderMap`] to inspect response headers.
    #[inline]
    pub fn headers(&self) -> &HeaderMap<HeaderValue> {
        self.res.headers()
    }

    /// Returns a mutable reference to the response headers.
    ///
    /// Use the returned [`HeaderMap`] to insert, append, or remove response
    /// headers.
    ///
    /// # Examples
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
        self.res.headers_mut()
    }

    /// Returns the HTTP version recorded in the response.
    ///
    /// This is response metadata; the server adapter determines how the
    /// response is ultimately transmitted.
    #[inline]
    pub fn version(&self) -> Version {
        self.res.version()
    }

    /// Returns a mutable reference to the HTTP version.
    ///
    /// Changes made through the returned reference update the underlying
    /// response metadata.
    #[inline]
    pub fn version_mut(&mut self) -> &mut Version {
        self.res.version_mut()
    }

    // ----- Cookies
    /// Returns an iterator over cookies set by this response.
    ///
    /// Each `Set-Cookie` header is parsed independently. Headers that
    /// cannot be converted to a string or parsed as a cookie are skipped.
    ///
    /// # Examples
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let mut response = HttpResponse::Ok().finish();
    /// response.add_cookie(&cookie::Cookie::new("session", "abc123")).unwrap();
    ///
    /// let cookie = response.cookies().next().unwrap();
    /// assert_eq!(cookie.name(), "session");
    /// ```
    #[inline]
    pub fn cookies(&self) -> impl Iterator<Item = cookie::Cookie<'static>> + '_ {
        self.headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|header| {
                cookie::Cookie::parse_encoded(header.to_str().ok()?)
                    .ok()
                    .map(|cookie| cookie.into_owned())
            })
    }

    /// Appends a cookie to this response.
    ///
    /// The cookie is serialized into a `Set-Cookie` header.
    ///
    /// # Errors
    ///
    /// Returns an error if the serialized cookie cannot be represented
    /// as a valid HTTP header value.
    ///
    /// # Examples
    ///
    /// ```
    /// use cookie::Cookie;
    /// use uniroute::HttpResponse;
    ///
    /// let mut response = HttpResponse::Ok().finish();
    /// response.add_cookie(&Cookie::new("session", "abc123")).unwrap();
    /// ```
    #[inline]
    pub fn add_cookie(
        &mut self,
        cookie: &cookie::Cookie<'_>,
    ) -> Result<(), http::header::InvalidHeaderValue> {
        let value = HeaderValue::from_str(&cookie.to_string())?;
        self.headers_mut().append(SET_COOKIE, value);
        Ok(())
    }

    /// Appends a removal cookie to this response.
    ///
    /// The removal cookie retains the name, path, and domain of the
    /// supplied cookie and instructs the client to delete the stored cookie.
    ///
    /// # Errors
    ///
    /// Returns an error if the serialized cookie cannot be represented
    /// as a valid HTTP header value.
    ///
    /// # Examples
    ///
    /// ```
    /// use cookie::Cookie;
    /// use uniroute::HttpResponse;
    ///
    /// let mut response = HttpResponse::Ok().finish();
    ///
    /// response
    ///     .add_removal_cookie(&Cookie::build(("session", "")).path("/").build())
    ///     .unwrap();
    /// ```
    #[inline]
    pub fn add_removal_cookie(
        &mut self,
        cookie: &cookie::Cookie<'_>,
    ) -> Result<(), http::header::InvalidHeaderValue> {
        let mut cookie = cookie.clone();
        cookie.make_removal();
        self.add_cookie(&cookie)
    }

    /// Removes all `Set-Cookie` headers for cookies with the given name.
    ///
    /// Headers that cannot be parsed as cookies are retained.
    ///
    /// Returns the number of matching headers removed.
    ///
    /// This removes cookies from the response; it does not instruct the
    /// client to delete cookies it has already stored. Use
    /// [`add_removal_cookie`](Self::add_removal_cookie) for that.
    ///
    /// # Examples
    ///
    /// ```
    /// use cookie::Cookie;
    /// use uniroute::HttpResponse;
    ///
    /// let mut response = HttpResponse::Ok().finish();
    /// response.add_cookie(&Cookie::new("session", "abc")).unwrap();
    /// response.add_cookie(&Cookie::new("theme", "dark")).unwrap();
    ///
    /// assert_eq!(response.del_cookie("session"), 1);
    /// ```
    pub fn del_cookie(&mut self, name: &str) -> usize {
        let headers = self.headers_mut();
        let values = headers
            .get_all(SET_COOKIE)
            .iter()
            .cloned()
            .collect::<Vec<_>>();

        headers.remove(SET_COOKIE);

        let mut removed = 0;

        for value in values {
            let matches = value
                .to_str()
                .ok()
                .and_then(|value| cookie::Cookie::parse_encoded(value).ok())
                .is_some_and(|cookie| cookie.name() == name);

            if matches {
                removed += 1;
            } else {
                headers.append(SET_COOKIE, value);
            }
        }

        removed
    }

    // ----- Body
    /// Returns a shared reference to the response body.
    ///
    /// The returned reference has the concrete body type `B`.
    #[inline]
    pub fn body(&self) -> &B {
        self.res.body()
    }

    /// Returns a mutable reference to the response body.
    ///
    /// Use this method to modify the body when its concrete type supports
    /// mutation.
    #[inline]
    pub fn body_mut(&mut self) -> &mut B {
        self.res.body_mut()
    }

    /// Replaces the response body with a value of another type.
    ///
    /// Consumes the response and returns an [`HttpResponse`] with body type
    /// `T`. The existing status, headers, HTTP version, and originating
    /// error are preserved.
    ///
    /// This method does not convert the old body into the new body. It
    /// discards the old body and installs the supplied value.
    ///
    /// # Examples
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
    ///
    /// assert_eq!(response.status(), http::StatusCode::OK);
    /// ```
    #[inline]
    pub fn set_body<T>(self, body: T) -> HttpResponse<T> {
        HttpResponse {
            res: self.res.map(|_| body),
            error: self.error,
        }
    }

    /// Consumes the response and returns its body.
    ///
    /// The response status, headers, HTTP version, and originating error
    /// are discarded.
    #[inline]
    pub fn into_body(self) -> B {
        self.res.into_body()
    }

    /// Splits the response into raw HTTP parts and body.
    ///
    /// Returns the `http` crate's [`Parts`] and the concrete body. Unlike
    /// [`into_parts`](Self::into_parts), this conversion discards the
    /// Uniroute-specific originating error because that error is not part
    /// of `http::Response`.
    ///
    /// Use [`into_parts`](Self::into_parts) when the error must be retained
    /// alongside the response metadata.
    pub fn into_http_parts(self) -> (Parts, B) {
        self.res.into_parts()
    }

    /// Consumes the response and separates its metadata from its body.
    ///
    /// Returns an [`HttpResponse`] containing the original response metadata
    /// and originating error, but with a unit body, together with the
    /// original body.
    ///
    /// # Examples
    ///
    /// ```
    /// use http_body_util::BodyExt;
    /// use uniroute::HttpResponse;
    ///
    /// # async fn example() {
    /// let response = HttpResponse::Ok().body("Hello");
    /// let (head, body) = response.into_parts();
    ///
    /// assert_eq!(head.status(), http::StatusCode::OK);
    ///
    /// let body = body.collect().await.unwrap().to_bytes();
    /// assert_eq!(body, "Hello");
    /// # }
    /// ```
    #[inline]
    pub fn into_parts(self) -> (HttpResponse<()>, B) {
        let (parts, body) = self.res.into_parts();

        (
            HttpResponse {
                res: Response::from_parts(parts, ()),
                error: self.error,
            },
            body,
        )
    }

    /// Consumes the response and drops its body.
    ///
    /// Returns a response with the original metadata and originating error,
    /// but with a unit body.
    ///
    /// # Examples
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello");
    /// let response = response.drop_body();
    ///
    /// assert_eq!(response.status(), http::StatusCode::OK);
    /// assert_eq!(*response.body(), ());
    /// ```
    #[inline]
    pub fn drop_body(self) -> HttpResponse<()> {
        let (parts, _) = self.res.into_parts();

        HttpResponse {
            res: Response::from_parts(parts, ()),
            error: self.error,
        }
    }

    /// Consumes the wrapper and returns the underlying [`http::Response`].
    ///
    /// The response metadata and body are preserved without conversion.
    /// The Uniroute-specific originating error is discarded.
    ///
    /// # Examples
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello");
    /// let response: http::Response<_> = response.into_inner();
    ///
    /// assert_eq!(response.status(), http::StatusCode::OK);
    /// ```
    #[inline]
    pub fn into_inner(self) -> Response<B> {
        self.res
    }

    /// Maps the response body to another type.
    ///
    /// The closure receives mutable access to the response metadata and
    /// ownership of the current body. This allows both the body and response
    /// metadata to be modified.
    ///
    /// The response metadata and originating error are preserved unless
    /// explicitly changed or discarded.
    ///
    /// # Examples
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello");
    ///
    /// let response = response.map_body(|parts, _body| {
    ///     parts.status = http::StatusCode::CREATED;
    ///     "Hello".len()
    /// });
    ///
    /// assert_eq!(response.status(), http::StatusCode::CREATED);
    /// assert_eq!(*response.body(), 5);
    /// ```
    #[inline]
    pub fn map_body<T, F>(self, f: F) -> HttpResponse<T>
    where
        F: FnOnce(&mut Parts, B) -> T,
    {
        let (mut parts, body) = self.res.into_parts();
        let body = f(&mut parts, body);

        HttpResponse {
            res: Response::from_parts(parts, body),
            error: self.error,
        }
    }

    // ----- Extensions
    /// Returns a shared reference to the response extensions.
    ///
    /// Extensions provide a type-based storage mechanism for response-local
    /// data. They are not transmitted to the client.
    #[inline]
    pub fn extensions(&self) -> &http::Extensions {
        self.res.extensions()
    }

    /// Returns a mutable reference to the response extensions.
    ///
    /// Extensions provide a type-based storage mechanism for response-local
    /// data. They are not transmitted to the client.
    #[inline]
    pub fn extensions_mut(&mut self) -> &mut http::Extensions {
        self.res.extensions_mut()
    }
}

// -------------------- Conversions --------------------

/// Wraps an [`http::Response`] in an [`HttpResponse`].
///
/// The response metadata and body are preserved without conversion.
/// The originating error is initialized to `None`.
impl<B> From<Response<B>> for HttpResponse<B> {
    #[inline]
    fn from(res: Response<B>) -> Self {
        Self::from_response(res)
    }
}

/// Extracts the underlying [`http::Response`] from an [`HttpResponse`].
///
/// The response metadata and body are preserved without conversion.
/// The Uniroute-specific originating error is discarded.
impl<B> From<HttpResponse<B>> for Response<B> {
    #[inline]
    fn from(response: HttpResponse<B>) -> Self {
        response.res
    }
}
