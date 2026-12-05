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

/// Builds an HTTP response.
///
/// `HttpResponseBuilder` provides a chainable API for configuring the response
/// status, HTTP version, headers, cookies, and body.
///
/// A response can be built with a byte body, an existing body implementation,
/// a streaming body, or a serialized JSON value.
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
    /// Creates a response builder with the given status.
    #[inline]
    pub fn new(status: StatusCode) -> Self {
        let mut response = Response::new(());
        *response.status_mut() = status;

        Self { response }
    }

    /// Sets the response status.
    #[inline]
    pub fn status(mut self, status: StatusCode) -> Self {
        *self.response.status_mut() = status;
        self
    }

    /// Sets the HTTP version.
    #[inline]
    pub fn version(mut self, version: Version) -> Self {
        *self.response.version_mut() = version;
        self
    }

    /// Inserts a response header.
    ///
    /// If a header with the same name already exists, its value is replaced.
    #[inline]
    pub fn insert_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.response.headers_mut().insert(name, value);
        self
    }

    /// Appends a response header.
    ///
    /// Unlike [`insert_header`](Self::insert_header), this preserves existing
    /// values for the same header name. This is useful for headers that can
    /// occur multiple times, such as `Set-Cookie`.
    #[inline]
    pub fn append_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.response.headers_mut().append(name, value);
        self
    }

    /// Removes a response header.
    #[inline]
    pub fn remove_header(mut self, name: HeaderName) -> Self {
        self.response.headers_mut().remove(name);
        self
    }

    /// Sets the response content type.
    ///
    /// Replaces any existing `Content-Type` header.
    #[inline]
    pub fn content_type(self, content_type: &'static str) -> Self {
        self.insert_header(CONTENT_TYPE, HeaderValue::from_static(content_type))
    }

    /// Builds a response with the given body.
    ///
    /// The body is converted into [`Bytes`], wrapped in [`Full`], and boxed
    /// into Uniroute's default response body type.
    ///
    /// The resulting response uses [`BoxBody`](crate::types::BoxBody), allowing
    /// different response body types to share a common type.
    #[inline]
    pub fn body<T>(self, body: T) -> HttpResponse
    where
        T: Into<Bytes>,
    {
        self.finish_with_body(Full::new(body.into()))
            .map_body(|body| -> BoxBody { Box::pin(BodyExt::map_err(body, UnirouteError::from)) })
    }

    /// Builds a response using an already-constructed body.
    ///
    /// Unlike [`body`](Self::body), this preserves the concrete body type
    /// instead of converting it into the default boxed body type.
    #[inline]
    pub fn message_body<B>(self, body: B) -> HttpResponse<B> {
        self.finish_with_body(body)
    }

    /// Builds a response with a streaming or custom body.
    ///
    /// This method preserves the supplied body type. The body must implement
    /// [`http_body::Body`].
    #[inline]
    pub fn streaming<B>(self, body: B) -> HttpResponse<B>
    where
        B: Body,
    {
        self.finish_with_body(body)
    }

    /// Serializes the value as JSON and builds a response.
    ///
    /// Sets the `Content-Type` header to `application/json` and serializes
    /// the supplied value into the response body.
    ///
    /// Returns a serialization error if the value cannot be serialized.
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
    /// Appends a `Set-Cookie` header rather than replacing existing cookies,
    /// allowing multiple cookies to be set on the same response.
    ///
    /// Returns an error if the cookie cannot be converted into a valid
    /// HTTP header value.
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

    /// Builds an empty response.
    ///
    /// The response body is an empty [`Bytes`] value.
    #[inline]
    pub fn finish(self) -> HttpResponse {
        self.body(Bytes::new())
    }

    /// Builds the response using the supplied body.
    ///
    /// Consumes the builder and combines its response parts with the given body.
    #[inline]
    fn finish_with_body<B>(self, body: B) -> HttpResponse<B> {
        let (parts, _) = self.response.into_parts();

        HttpResponse::from_response(Response::from_parts(parts, body))
    }
}

// -------------------- Status shortcuts --------------------

impl HttpResponse {
    /// Creates a builder with status `200 OK`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn Ok() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::OK)
    }

    /// Creates a builder with status `201 Created`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn Created() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::CREATED)
    }

    /// Creates a builder with status `202 Accepted`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn Accepted() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::ACCEPTED)
    }

    /// Creates a builder with status `204 No Content`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn NoContent() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::NO_CONTENT)
    }

    /// Creates a builder with status `400 Bad Request`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn BadRequest() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::BAD_REQUEST)
    }

    /// Creates a builder with status `401 Unauthorized`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn Unauthorized() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::UNAUTHORIZED)
    }

    /// Creates a builder with status `403 Forbidden`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn Forbidden() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::FORBIDDEN)
    }

    /// Creates a builder with status `404 Not Found`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn NotFound() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::NOT_FOUND)
    }

    /// Creates a builder with status `405 Method Not Allowed`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn MethodNotAllowed() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::METHOD_NOT_ALLOWED)
    }

    /// Creates a builder with status `409 Conflict`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn Conflict() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::CONFLICT)
    }

    /// Creates a builder with status `422 Unprocessable Entity`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn UnprocessableEntity() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::UNPROCESSABLE_ENTITY)
    }

    /// Creates a builder with status `500 Internal Server Error`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn InternalServerError() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::INTERNAL_SERVER_ERROR)
    }

    /// Creates a builder with status `501 Not Implemented`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn NotImplemented() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::NOT_IMPLEMENTED)
    }

    /// Creates a builder with status `502 Bad Gateway`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn BadGateway() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::BAD_GATEWAY)
    }

    /// Creates a builder with status `503 Service Unavailable`.
    #[allow(non_snake_case)]
    #[inline]
    pub fn ServiceUnavailable() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::SERVICE_UNAVAILABLE)
    }

    /// Creates a builder with an arbitrary status.
    #[inline]
    pub fn build(status: StatusCode) -> HttpResponseBuilder {
        HttpResponseBuilder::new(status)
    }
}
