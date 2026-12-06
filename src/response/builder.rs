use bytes::Bytes;
use http::{
    HeaderName, HeaderValue, Response, StatusCode, Version,
    header::{CONTENT_TYPE, SET_COOKIE},
};
use http_body::Body;
use http_body_util::{BodyExt, Full};
use serde::Serialize;

use crate::{UnirouteError, types::BoxBody};

use super::{Cookie, HttpResponse};

/// Builds an HTTP response using a chainable configuration API.
///
/// `HttpResponseBuilder` configures the status, HTTP version, headers, cookies,
/// and body of a response. It is created through one of the status shortcuts
/// on [`HttpResponse`], or through [`HttpResponse::build`] for an arbitrary
/// status code.
///
/// A response body can be supplied in several ways:
///
/// - [`body`](Self::body) converts the supplied value into [`Bytes`] and
///   returns a response using Uniroute's default boxed body type.
/// - [`message_body`](Self::message_body) preserves an existing body type.
/// - [`streaming`](Self::streaming) accepts a custom or streaming HTTP body.
/// - [`json`](Self::json) serializes a value into a JSON response.
/// - [`finish`](Self::finish) creates a response with an empty body.
///
/// Builder methods consume and return the builder, allowing them to be
/// chained. Methods that can fail, such as [`json`](Self::json) and
/// [`cookie`](Self::cookie), return a `Result`.
///
/// # Example
///
/// ```
/// use http::header::LOCATION;
/// use http::HeaderValue;
/// use uniroute::HttpResponse;
///
/// let response = HttpResponse::Created()
///     .insert_header(LOCATION, HeaderValue::from_static("/users/42"))
///     .body("User created");
/// ```
pub struct HttpResponseBuilder {
    response: Response<()>,
}

impl HttpResponseBuilder {
    /// Creates a response builder with the supplied status code.
    ///
    /// The response starts with the default HTTP version, no headers, and
    /// an empty placeholder body. Configure the response using the builder
    /// methods before creating its final body.
    ///
    /// Most applications will use a status shortcut such as
    /// [`HttpResponse::Ok`] or [`HttpResponse::NotFound`] instead.
    ///
    /// # Example
    ///
    /// ```
    /// use http::StatusCode;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::build(StatusCode::IM_A_TEAPOT)
    ///     .body("I'm a teapot");
    /// ```
    #[inline]
    pub fn new(status: StatusCode) -> Self {
        let mut response = Response::new(());
        *response.status_mut() = status;

        Self { response }
    }

    /// Sets the response status code.
    ///
    /// Replaces the status previously configured on this builder.
    ///
    /// # Example
    ///
    /// ```
    /// use http::StatusCode;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok()
    ///     .status(StatusCode::ACCEPTED)
    ///     .finish();
    /// ```
    #[inline]
    pub fn status(mut self, status: StatusCode) -> Self {
        *self.response.status_mut() = status;
        self
    }

    /// Sets the HTTP version recorded in the response.
    ///
    /// This changes the version metadata on the response. It does not
    /// configure the underlying server or guarantee that the server will
    /// transmit the response using that version.
    ///
    /// # Example
    ///
    /// ```
    /// use http::Version;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok()
    ///     .version(Version::HTTP_11)
    ///     .body("Hello");
    /// ```
    #[inline]
    pub fn version(mut self, version: Version) -> Self {
        *self.response.version_mut() = version;
        self
    }

    /// Inserts a response header.
    ///
    /// If a header with the same name already exists, its existing value
    /// is replaced.
    ///
    /// Use [`append_header`](Self::append_header) when multiple values for
    /// the same header name must be retained, such as multiple `Set-Cookie`
    /// headers.
    ///
    /// # Example
    ///
    /// ```
    /// use http::header::CONTENT_TYPE;
    /// use http::HeaderValue;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok()
    ///     .insert_header(
    ///         CONTENT_TYPE,
    ///         HeaderValue::from_static("text/plain"),
    ///     )
    ///     .body("Hello");
    /// ```
    #[inline]
    pub fn insert_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.response.headers_mut().insert(name, value);
        self
    }

    /// Appends a response header without removing existing values.
    ///
    /// Unlike [`insert_header`](Self::insert_header), this preserves
    /// previously added values with the same header name.
    ///
    /// This is useful for headers that can occur multiple times, including
    /// `Set-Cookie`.
    ///
    /// # Example
    ///
    /// ```
    /// use http::header::SET_COOKIE;
    /// use http::HeaderValue;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok()
    ///     .append_header(
    ///         SET_COOKIE,
    ///         HeaderValue::from_static("first=one; HttpOnly"),
    ///     )
    ///     .append_header(
    ///         SET_COOKIE,
    ///         HeaderValue::from_static("second=two; HttpOnly"),
    ///     )
    ///     .finish();
    /// ```
    #[inline]
    pub fn append_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.response.headers_mut().append(name, value);
        self
    }

    /// Removes all values associated with a response header name.
    ///
    /// If the header is not present, the response is left unchanged.
    ///
    /// # Example
    ///
    /// ```
    /// use http::header::CONTENT_TYPE;
    /// use http::HeaderValue;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok()
    ///     .insert_header(
    ///         CONTENT_TYPE,
    ///         HeaderValue::from_static("text/plain"),
    ///     )
    ///     .remove_header(CONTENT_TYPE)
    ///     .finish();
    /// ```
    #[inline]
    pub fn remove_header(mut self, name: HeaderName) -> Self {
        self.response.headers_mut().remove(name);
        self
    }

    /// Sets the response `Content-Type` header.
    ///
    /// Replaces any existing `Content-Type` header. The supplied value must
    /// be a compile-time string literal because it is converted using
    /// [`HeaderValue::from_static`].
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok()
    ///     .content_type("text/plain; charset=utf-8")
    ///     .body("Hello");
    /// ```
    #[inline]
    pub fn content_type(self, content_type: &'static str) -> Self {
        self.insert_header(CONTENT_TYPE, HeaderValue::from_static(content_type))
    }

    /// Builds a response with a byte-oriented body.
    ///
    /// The supplied value is converted into [`Bytes`], wrapped in
    /// [`Full`], and adapted to Uniroute's default boxed response body type,
    /// [`BoxBody`](crate::types::BoxBody).
    ///
    /// This allows values such as strings, byte vectors, and `Bytes` to be
    /// used as response bodies without specifying an HTTP body implementation.
    ///
    /// The resulting body uses [`UnirouteError`] as its error type.
    ///
    /// For an existing body implementation that should retain its concrete
    /// type, use [`message_body`](Self::message_body) or
    /// [`streaming`](Self::streaming).
    ///
    /// # Example
    ///
    /// ```
    /// use bytes::Bytes;
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::Ok().body("Hello, world!");
    ///
    /// let response = HttpResponse::Ok().body(Bytes::from_static(b"Hello"));
    /// ```
    #[inline]
    pub fn body<T>(self, body: T) -> HttpResponse
    where
        T: Into<Bytes>,
    {
        self.finish_with_body(Full::new(body.into()))
            .map_body(|body| -> BoxBody { Box::pin(BodyExt::map_err(body, UnirouteError::from)) })
    }

    /// Builds a response using an existing HTTP body.
    ///
    /// Unlike [`body`](Self::body), this method preserves the supplied
    /// body's concrete type instead of converting it into [`BoxBody`].
    ///
    /// The body type is not restricted to a particular implementation by
    /// this method. When the response is passed through a handler, its body
    /// must also satisfy the bounds required by the handler and response
    /// conversion APIs.
    ///
    /// Use this method when working with an existing body value. For
    /// streaming bodies, [`streaming`](Self::streaming) provides an
    /// equivalent body-preserving interface.
    ///
    /// # Example
    ///
    /// ```
    /// use bytes::Bytes;
    /// use http_body_util::Full;
    /// use uniroute::HttpResponse;
    ///
    /// let body = Full::new(Bytes::from_static(b"Hello"));
    /// let response = HttpResponse::Ok().message_body(body);
    /// ```
    #[inline]
    pub fn message_body<B>(self, body: B) -> HttpResponse<B> {
        self.finish_with_body(body)
    }

    /// Builds a response with a custom or streaming HTTP body.
    ///
    /// The supplied body is retained without conversion or buffering.
    /// This allows the response to use body implementations that produce
    /// data incrementally.
    ///
    /// The body must implement [`http_body::Body`]. This method does not
    /// impose additional `Send` or `'static` bounds; those may be required
    /// when the response is used in a particular handler or server adapter.
    ///
    /// # Example
    ///
    /// ```
    /// use bytes::Bytes;
    /// use http_body_util::Full;
    /// use uniroute::HttpResponse;
    ///
    /// let body = Full::new(Bytes::from_static(b"Stream-compatible body"));
    ///
    /// let response = HttpResponse::Ok().streaming(body);
    /// ```
    #[inline]
    pub fn streaming<B>(self, body: B) -> HttpResponse<B>
    where
        B: Body,
    {
        self.finish_with_body(body)
    }

    /// Serializes a value as JSON and builds a response.
    ///
    /// The response body contains the serialized JSON bytes and the
    /// `Content-Type` header is set to `application/json`.
    ///
    /// If a `Content-Type` header was previously configured, it is replaced.
    ///
    /// Returns a [`serde_json::Error`] if serialization fails.
    ///
    /// # Example
    ///
    /// ```
    /// use serde::Serialize;
    /// use uniroute::HttpResponse;
    ///
    /// #[derive(Serialize)]
    /// struct User {
    ///     id: u64,
    ///     name: String,
    /// }
    ///
    /// let user = User {
    ///     id: 42,
    ///     name: "Alice".into(),
    /// };
    ///
    /// let response = HttpResponse::Ok().json(&user).unwrap();
    /// ```
    pub fn json<T>(self, value: &T) -> Result<HttpResponse, serde_json::Error>
    where
        T: Serialize + ?Sized,
    {
        let body = serde_json::to_vec(value)?;

        let response = self
            .insert_header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
            .body(Bytes::from(body));

        Ok(response)
    }

    /// Adds a cookie to the response.
    ///
    /// The cookie is serialized and appended as a `Set-Cookie` header.
    /// Existing `Set-Cookie` headers are preserved, so a response can
    /// contain multiple cookies.
    ///
    /// The argument can be any value convertible into [`Cookie`].
    ///
    /// Returns an [`http::header::InvalidHeaderValue`] if the serialized
    /// cookie cannot be represented as a valid HTTP header value.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Cookie, HttpResponse};
    ///
    /// let response = HttpResponse::Ok()
    ///     .cookie(Cookie::new("session", "abc123"))
    ///     .unwrap()
    ///     .body("Logged in");
    /// ```
    pub fn cookie<'c, C>(mut self, cookie: C) -> Result<Self, http::header::InvalidHeaderValue>
    where
        C: Into<Cookie<'c>>,
    {
        let cookie = cookie.into();
        let value = HeaderValue::from_bytes(cookie.to_string().as_bytes())?;

        self.response.headers_mut().append(SET_COOKIE, value);

        Ok(self)
    }

    /// Builds a response with an empty body.
    ///
    /// The response body is an empty [`Bytes`] value and is converted into
    /// Uniroute's default boxed response body type.
    ///
    /// Any status, version, or headers configured on the builder are
    /// preserved.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::HttpResponse;
    ///
    /// let response = HttpResponse::NoContent().finish();
    /// ```
    #[inline]
    pub fn finish(self) -> HttpResponse {
        self.body(Bytes::new())
    }

    /// Combines the configured response metadata with the supplied body.
    ///
    /// Consumes the builder and creates an [`HttpResponse`] containing the
    /// configured status, headers, and HTTP version together with `body`.
    ///
    /// This method is used internally by the public body-building methods.
    #[inline]
    fn finish_with_body<B>(self, body: B) -> HttpResponse<B> {
        let (parts, _) = self.response.into_parts();

        HttpResponse::from_response(Response::from_parts(parts, body))
    }
}

// -------------------- Status shortcuts --------------------

/// Generates the status-specific response builder methods.
///
/// Each generated method creates an [`HttpResponseBuilder`] initialized
/// with its corresponding [`StatusCode`]. The generated methods are
/// available directly on [`HttpResponse`].
macro_rules! status_shortcuts {
    (
        $(
            $(#[$docs:meta])*
            ($method:ident, $status:ident);
        )+
    ) => {
        impl HttpResponse {
            $(
                $(#[$docs])*
                #[allow(non_snake_case)]
                #[inline]
                pub fn $method() -> HttpResponseBuilder {
                    HttpResponseBuilder::new(StatusCode::$status)
                }
            )+

            /// Creates a response builder with an arbitrary status code.
            ///
            /// Use this method when the required status does not have a
            /// dedicated shortcut, or when the status is determined at runtime.
            ///
            /// # Example
            ///
            /// ```
            /// use http::StatusCode;
            /// use uniroute::HttpResponse;
            ///
            /// let status = StatusCode::from_u16(418).unwrap();
            /// let response = HttpResponse::build(status).body("I'm a teapot");
            /// ```
            #[inline]
            pub fn build(status: StatusCode) -> HttpResponseBuilder {
                HttpResponseBuilder::new(status)
            }
        }
    };
}

status_shortcuts! {
    /// Creates a builder with status `100 Continue`.
    (Continue, CONTINUE);
    /// Creates a builder with status `101 Switching Protocols`.
    (SwitchingProtocols, SWITCHING_PROTOCOLS);
    /// Creates a builder with status `102 Processing`.
    (Processing, PROCESSING);
    /// Creates a builder with status `103 Early Hints`.
    (EarlyHints, EARLY_HINTS);

    /// Creates a builder with status `200 OK`.
    (Ok, OK);
    /// Creates a builder with status `201 Created`.
    (Created, CREATED);
    /// Creates a builder with status `202 Accepted`.
    (Accepted, ACCEPTED);
    /// Creates a builder with status `203 Non-Authoritative Information`.
    (NonAuthoritativeInformation, NON_AUTHORITATIVE_INFORMATION);
    /// Creates a builder with status `204 No Content`.
    (NoContent, NO_CONTENT);
    /// Creates a builder with status `205 Reset Content`.
    (ResetContent, RESET_CONTENT);
    /// Creates a builder with status `206 Partial Content`.
    (PartialContent, PARTIAL_CONTENT);
    /// Creates a builder with status `207 Multi-Status`.
    (MultiStatus, MULTI_STATUS);
    /// Creates a builder with status `208 Already Reported`.
    (AlreadyReported, ALREADY_REPORTED);
    /// Creates a builder with status `226 IM Used`.
    (ImUsed, IM_USED);

    /// Creates a builder with status `300 Multiple Choices`.
    (MultipleChoices, MULTIPLE_CHOICES);
    /// Creates a builder with status `301 Moved Permanently`.
    (MovedPermanently, MOVED_PERMANENTLY);
    /// Creates a builder with status `302 Found`.
    (Found, FOUND);
    /// Creates a builder with status `303 See Other`.
    (SeeOther, SEE_OTHER);
    /// Creates a builder with status `304 Not Modified`.
    (NotModified, NOT_MODIFIED);
    /// Creates a builder with status `305 Use Proxy`.
    (UseProxy, USE_PROXY);
    /// Creates a builder with status `307 Temporary Redirect`.
    (TemporaryRedirect, TEMPORARY_REDIRECT);
    /// Creates a builder with status `308 Permanent Redirect`.
    (PermanentRedirect, PERMANENT_REDIRECT);

    /// Creates a builder with status `400 Bad Request`.
    (BadRequest, BAD_REQUEST);
    /// Creates a builder with status `401 Unauthorized`.
    (Unauthorized, UNAUTHORIZED);
    /// Creates a builder with status `402 Payment Required`.
    (PaymentRequired, PAYMENT_REQUIRED);
    /// Creates a builder with status `403 Forbidden`.
    (Forbidden, FORBIDDEN);
    /// Creates a builder with status `404 Not Found`.
    (NotFound, NOT_FOUND);
    /// Creates a builder with status `405 Method Not Allowed`.
    (MethodNotAllowed, METHOD_NOT_ALLOWED);
    /// Creates a builder with status `406 Not Acceptable`.
    (NotAcceptable, NOT_ACCEPTABLE);
    /// Creates a builder with status `407 Proxy Authentication Required`.
    (ProxyAuthenticationRequired, PROXY_AUTHENTICATION_REQUIRED);
    /// Creates a builder with status `408 Request Timeout`.
    (RequestTimeout, REQUEST_TIMEOUT);
    /// Creates a builder with status `409 Conflict`.
    (Conflict, CONFLICT);
    /// Creates a builder with status `410 Gone`.
    (Gone, GONE);
    /// Creates a builder with status `411 Length Required`.
    (LengthRequired, LENGTH_REQUIRED);
    /// Creates a builder with status `412 Precondition Failed`.
    (PreconditionFailed, PRECONDITION_FAILED);
    /// Creates a builder with status `413 Payload Too Large`.
    (PayloadTooLarge, PAYLOAD_TOO_LARGE);
    /// Creates a builder with status `414 URI Too Long`.
    (UriTooLong, URI_TOO_LONG);
    /// Creates a builder with status `415 Unsupported Media Type`.
    (UnsupportedMediaType, UNSUPPORTED_MEDIA_TYPE);
    /// Creates a builder with status `416 Range Not Satisfiable`.
    (RangeNotSatisfiable, RANGE_NOT_SATISFIABLE);
    /// Creates a builder with status `417 Expectation Failed`.
    (ExpectationFailed, EXPECTATION_FAILED);
    /// Creates a builder with status `418 I'm a teapot`.
    (ImATeapot, IM_A_TEAPOT);
    /// Creates a builder with status `421 Misdirected Request`.
    (MisdirectedRequest, MISDIRECTED_REQUEST);
    /// Creates a builder with status `422 Unprocessable Entity`.
    (UnprocessableEntity, UNPROCESSABLE_ENTITY);
    /// Creates a builder with status `423 Locked`.
    (Locked, LOCKED);
    /// Creates a builder with status `424 Failed Dependency`.
    (FailedDependency, FAILED_DEPENDENCY);
    /// Creates a builder with status `425 Too Early`.
    (TooEarly, TOO_EARLY);
    /// Creates a builder with status `426 Upgrade Required`.
    (UpgradeRequired, UPGRADE_REQUIRED);
    /// Creates a builder with status `428 Precondition Required`.
    (PreconditionRequired, PRECONDITION_REQUIRED);
    /// Creates a builder with status `429 Too Many Requests`.
    (TooManyRequests, TOO_MANY_REQUESTS);
    /// Creates a builder with status `431 Request Header Fields Too Large`.
    (RequestHeaderFieldsTooLarge, REQUEST_HEADER_FIELDS_TOO_LARGE);
    /// Creates a builder with status `451 Unavailable For Legal Reasons`.
    (UnavailableForLegalReasons, UNAVAILABLE_FOR_LEGAL_REASONS);

    /// Creates a builder with status `500 Internal Server Error`.
    (InternalServerError, INTERNAL_SERVER_ERROR);
    /// Creates a builder with status `501 Not Implemented`.
    (NotImplemented, NOT_IMPLEMENTED);
    /// Creates a builder with status `502 Bad Gateway`.
    (BadGateway, BAD_GATEWAY);
    /// Creates a builder with status `503 Service Unavailable`.
    (ServiceUnavailable, SERVICE_UNAVAILABLE);
    /// Creates a builder with status `504 Gateway Timeout`.
    (GatewayTimeout, GATEWAY_TIMEOUT);
    /// Creates a builder with status `505 HTTP Version Not Supported`.
    (HttpVersionNotSupported, HTTP_VERSION_NOT_SUPPORTED);
    /// Creates a builder with status `506 Variant Also Negotiates`.
    (VariantAlsoNegotiates, VARIANT_ALSO_NEGOTIATES);
    /// Creates a builder with status `507 Insufficient Storage`.
    (InsufficientStorage, INSUFFICIENT_STORAGE);
    /// Creates a builder with status `508 Loop Detected`.
    (LoopDetected, LOOP_DETECTED);
    /// Creates a builder with status `510 Not Extended`.
    (NotExtended, NOT_EXTENDED);
    /// Creates a builder with status `511 Network Authentication Required`.
    (NetworkAuthenticationRequired, NETWORK_AUTHENTICATION_REQUIRED);
}
