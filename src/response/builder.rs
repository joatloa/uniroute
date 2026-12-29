//! Response builder and status-specific builder shortcuts.

use bytes::Bytes;
use http::{
    HeaderName, HeaderValue, Response, StatusCode, Version,
    header::{CONTENT_TYPE, SET_COOKIE},
};
use http_body::Body;
use http_body_util::{BodyExt, Full};
use serde::Serialize;

use crate::{UnirouteError, header::TryIntoHeaderPair, types::BoxBody, utils::empty_response};

use super::{Cookie, HttpResponse};

/// A builder for constructing HTTP responses.
///
/// `HttpResponseBuilder` provides methods for configuring response metadata,
/// headers, cookies, extensions, and the response body.
///
/// Configuration methods take `&mut self` and return `&mut Self`, allowing
/// multiple settings to be chained. Header conversion and JSON serialization
/// errors are stored in the builder rather than returned immediately. When
/// the response is finalized, the status becomes `500 Internal Server Error`
/// and the originating error is attached to the resulting [`HttpResponse`].
/// The first stored error is retained.
///
/// Finalizing methods such as [`body`](Self::body), [`json`](Self::json), and
/// [`finish`](Self::finish) consume the current response state. Calling one
/// of them again on the same builder panics; use [`take`](Self::take) before
/// finalization when you need to reuse a builder.
///
/// # Examples
///
/// Creating a response with a status code and custom headers:
///
/// ```
/// use http::{header, HeaderValue, StatusCode};
/// use uniroute::HttpResponse;
///
/// let mut builder = HttpResponse::build(StatusCode::CREATED);
///
/// let response = builder
///     .content_type("text/plain")
///     .body("Resource created");
/// ```
///
/// Building a JSON response:
///
/// ```
/// use http::StatusCode;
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
///     id: 1,
///     name: "Alice".to_owned(),
/// };
///
/// let mut builder = HttpResponse::build(StatusCode::OK);
/// let response = builder.json(&user);
/// ```
///
/// Adding a cookie:
///
/// ```
/// use cookie::Cookie;
/// use http::StatusCode;
/// use uniroute::HttpResponse;
///
/// let mut builder = HttpResponse::build(StatusCode::OK);
///
/// let response = builder
///     .cookie(Cookie::new("session", "abc123"))
///     .body("Authenticated");
/// ```
pub struct HttpResponseBuilder {
    response: Option<Response<BoxBody>>,
    error: Option<UnirouteError>,
}

impl HttpResponseBuilder {
    /// Creates a new response builder with the given status code.
    ///
    /// The response is initialized with an empty body. The body can be
    /// replaced using [`body`](Self::body), [`message_body`](Self::message_body),
    /// or [`streaming`](Self::streaming).
    ///
    /// # Examples
    ///
    /// ```
    /// use http::StatusCode;
    /// use uniroute::HttpResponse;
    ///
    /// let mut builder = HttpResponse::build(StatusCode::CREATED);
    /// let response = builder.finish();
    ///
    /// assert_eq!(response.status(), StatusCode::CREATED);
    /// ```
    pub fn new(status: StatusCode) -> Self {
        Self {
            response: Some(empty_response(status)),
            error: None,
        }
    }

    /// Sets the response status code.
    ///
    /// This change is ignored after a builder error has been stored or after
    /// the response has been taken/finalized. Returns the builder to allow
    /// further configuration.
    pub fn status(&mut self, status: StatusCode) -> &mut Self {
        if let Some(response) = self.inner_mut() {
            *response.status_mut() = status;
        }

        self
    }

    /// Sets the HTTP protocol version recorded in the response.
    ///
    /// This is response metadata; the server adapter decides which protocol
    /// version is used on the connection. The change is ignored after a
    /// builder error has been stored or the response has been finalized.
    pub fn version(&mut self, version: Version) -> &mut Self {
        if let Some(response) = self.inner_mut() {
            *response.version_mut() = version;
        }

        self
    }

    /// Inserts a header into the response.
    ///
    /// If a header with the same name already exists, its existing values
    /// are replaced. If the name or value cannot be converted into a valid
    /// HTTP header, the first conversion error is stored; the response is
    /// finalized as a `500 Internal Server Error` and exposes the error via
    /// [`HttpResponse::error`].
    ///
    /// Returns the builder to allow further configuration.
    pub fn insert_header<H>(&mut self, header: H) -> &mut Self
    where
        H: TryIntoHeaderPair,
    {
        match header.try_into_pair() {
            Ok((name, value)) => {
                if let Some(response) = self.inner_mut() {
                    response.headers_mut().insert(name, value);
                }

                self
            }
            Err(error) => {
                self.set_error(error);

                self
            }
        }
    }

    /// Appends a header to the response.
    ///
    /// Unlike [`insert_header`](Self::insert_header), this method preserves
    /// existing values for the same header name. Invalid header inputs are
    /// stored as builder errors and attached to the finalized response.
    ///
    /// Returns the builder to allow further configuration.
    pub fn append_header<H>(&mut self, header: H) -> &mut Self
    where
        H: TryIntoHeaderPair,
    {
        match header.try_into_pair() {
            Ok((name, value)) => {
                if let Some(response) = self.inner_mut() {
                    response.headers_mut().append(name, value);
                }

                self
            }
            Err(error) => {
                self.set_error(error);

                self
            }
        }
    }

    /// Removes all values associated with a header name.
    ///
    /// Returns the builder to allow further configuration.
    pub fn remove_header(&mut self, name: HeaderName) -> &mut Self {
        if let Some(response) = self.inner_mut() {
            response.headers_mut().remove(name);
        }

        self
    }

    /// Sets the response content type.
    ///
    /// Replaces any existing `Content-Type` header with the supplied value.
    /// Invalid values are handled like [`insert_header`](Self::insert_header):
    /// the error is stored and appears on the finalized response.
    pub fn content_type<V>(&mut self, content_type: V) -> &mut Self
    where
        V: TryInto<HeaderValue>,
        V::Error: std::error::Error + Send + Sync + 'static,
    {
        self.insert_header((CONTENT_TYPE, content_type))
    }

    /// Adds a cookie to the response.
    ///
    /// The cookie is serialized and appended as a `Set-Cookie` header.
    /// Existing cookies are preserved. If the cookie cannot be represented
    /// as a valid header value, the error is stored and returned when the
    /// response is finalized.
    pub fn cookie<C>(&mut self, cookie: C) -> &mut Self
    where
        C: Into<Cookie<'static>>,
    {
        let cookie = cookie.into();

        match HeaderValue::from_str(&cookie.to_string()) {
            Ok(value) => self.append_header((SET_COOKIE, value)),
            Err(error) => self.set_error(UnirouteError::Internal(Box::new(error))),
        }
    }

    /// Returns a reference to the response extensions.
    ///
    /// Extensions provide a type-based storage mechanism for attaching
    /// application-defined data to the response.
    ///
    /// Returns `None` if the response has already been taken or finalized,
    /// or if the builder has encountered an error.
    pub fn extensions(&self) -> Option<&http::Extensions> {
        self.inner().map(Response::extensions)
    }

    /// Returns a mutable reference to the response extensions.
    ///
    /// Extensions provide a type-based storage mechanism for attaching
    /// application-defined data to the response.
    ///
    /// Returns `None` if the builder has encountered an error, or if the
    /// response has already been taken or finalized.
    pub fn extensions_mut(&mut self) -> Option<&mut http::Extensions> {
        self.inner_mut().map(Response::extensions_mut)
    }

    /// Sets the response body.
    ///
    /// The supplied value is converted into [`Bytes`] and wrapped in a
    /// full body. The resulting response uses Uniroute's default
    /// type-erased [`BoxBody`].
    ///
    /// This finalizes the builder. If a configuration error was stored,
    /// the response status is changed to `500 Internal Server Error` and
    /// the originating error is available through [`HttpResponse::error`].
    pub fn body<T>(&mut self, body: T) -> HttpResponse
    where
        T: Into<Bytes>,
    {
        let body = Full::new(body.into()).map_err(UnirouteError::from);
        let body: BoxBody = Box::pin(body);

        self.finish_with_body(body)
    }

    /// Sets the response body without boxing it.
    ///
    /// This method preserves the concrete body type in the returned
    /// [`HttpResponse`]. The body must produce [`Bytes`] and use
    /// [`UnirouteError`] as its error type. This finalizes the builder and
    /// returns the body without boxing it.
    pub fn message_body<B>(&mut self, body: B) -> HttpResponse<B>
    where
        B: Body<Data = Bytes, Error = UnirouteError> + 'static,
    {
        self.finish_with_body(body)
    }

    /// Sets a streaming response body without boxing it.
    ///
    /// This method is intended for bodies that produce data incrementally.
    /// The concrete body type is preserved in the returned
    /// [`HttpResponse`]. The body must produce [`Bytes`] and use
    /// [`UnirouteError`] as its error type. This finalizes the builder.
    pub fn streaming<B>(&mut self, body: B) -> HttpResponse<B>
    where
        B: Body<Data = Bytes, Error = UnirouteError> + 'static,
    {
        self.finish_with_body(body)
    }

    /// Serializes a value as JSON and sets it as the response body.
    ///
    /// The response content type is set to `application/json`, unless the
    /// builder already has one, such as `application/problem+json`.
    ///
    /// This method finalizes the builder and returns an [`HttpResponse`],
    /// not a `Result`. If serialization fails, it produces an empty-body
    /// `500 Internal Server Error` response and stores the serialization
    /// error for inspection through [`HttpResponse::error`]. Any earlier
    /// builder error is preserved instead of being replaced.
    pub fn json(&mut self, value: impl Serialize) -> HttpResponse {
        match serde_json::to_vec(&value) {
            Ok(body) => {
                let has_content_type = self
                    .inner()
                    .is_some_and(|response| response.headers().contains_key(CONTENT_TYPE));
                if !has_content_type {
                    self.content_type("application/json");
                }
                self.body(body)
            }
            Err(error) => {
                self.set_error(UnirouteError::Serialization(Box::new(error)));

                let body = Full::new(Bytes::new()).map_err(UnirouteError::from);
                let body: BoxBody = Box::pin(body);

                self.finish_with_body(body)
            }
        }
    }

    /// Finalizes the response with an empty body.
    ///
    /// Any configuration error stored by the builder is associated with
    /// the resulting response. If an error was stored, the final status is
    /// `500 Internal Server Error`; otherwise the configured status is kept.
    ///
    /// This finalizes the builder. A second finalization without calling
    /// [`take`](Self::take) panics.
    pub fn finish(&mut self) -> HttpResponse {
        self.body(Bytes::new())
    }

    /// Takes the current response and any stored error, leaving the builder
    /// initialized with a fresh `200 OK` response.
    ///
    /// This transfers the current response construction state into another
    /// builder while allowing the original builder to be reused. The original
    /// builder is reset to a fresh `200 OK` response with no stored error.
    pub fn take(&mut self) -> Self {
        let taken = Self {
            response: self.response.take(),
            error: self.error.take(),
        };

        self.response = Some(empty_response(StatusCode::OK));

        taken
    }

    /// Returns the response being constructed if no error has occurred.
    fn inner(&self) -> Option<&Response<BoxBody>> {
        if self.error.is_some() {
            None
        } else {
            self.response.as_ref()
        }
    }

    /// Returns the response being constructed mutably if no error has
    /// occurred.
    fn inner_mut(&mut self) -> Option<&mut Response<BoxBody>> {
        if self.error.is_some() {
            None
        } else {
            self.response.as_mut()
        }
    }

    /// Stores the first error encountered while building the response.
    ///
    /// Subsequent errors are ignored so that the original failure is
    /// preserved and returned when the response is finalized.
    fn set_error(&mut self, error: UnirouteError) -> &mut Self {
        if self.error.is_none() {
            self.error = Some(error);
        }

        self
    }

    /// Finalizes the response using the supplied body.
    ///
    /// If a configuration or serialization error has been stored, the
    /// response status is changed to `500 Internal Server Error` and the
    /// error is attached to the resulting response. The supplied body and
    /// response metadata are retained.
    fn finish_with_body<B>(&mut self, body: B) -> HttpResponse<B>
    where
        B: Body<Data = Bytes, Error = UnirouteError> + 'static,
    {
        let response = self
            .response
            .take()
            .expect("response builder has already been finalized");

        let (mut parts, _) = response.into_parts();

        if let Some(error) = self.error.take() {
            parts.status = StatusCode::INTERNAL_SERVER_ERROR;

            return HttpResponse::from_response_with_error(
                Response::from_parts(parts, body),
                error,
            );
        }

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
