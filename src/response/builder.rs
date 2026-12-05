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
    #[inline]
    pub fn insert_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.response.headers_mut().insert(name, value);
        self
    }

    /// Appends a response header.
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
    #[inline]
    pub fn content_type(self, content_type: &'static str) -> Self {
        self.insert_header(CONTENT_TYPE, HeaderValue::from_static(content_type))
    }

    /// Builds a response with the given body.
    ///
    /// The body is converted into `Bytes`, wrapped in `Full`, and boxed.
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
    /// Unlike `body()`, this preserves the concrete body type.
    #[inline]
    pub fn message_body<B>(self, body: B) -> HttpResponse<B> {
        self.finish_with_body(body)
    }

    /// Builds a response with a streaming or custom body.
    #[inline]
    pub fn streaming<B>(self, body: B) -> HttpResponse<B>
    where
        B: Body,
    {
        self.finish_with_body(body)
    }

    /// Serializes the value as JSON and builds a response.
    ///
    /// Returns a serialization error if the value cannot be serialized.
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
    /// Appends a `Set-Cookie` header rather than replacing existing cookies.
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
    #[inline]
    pub fn finish(self) -> HttpResponse {
        self.body(Bytes::new())
    }

    /// Builds the response using the supplied body.
    #[inline]
    fn finish_with_body<B>(self, body: B) -> HttpResponse<B> {
        let (parts, _) = self.response.into_parts();

        HttpResponse::from_response(Response::from_parts(parts, body))
    }
}

// -------------------- Status shortcuts --------------------

impl HttpResponse {
    #[allow(non_snake_case)]
    #[inline]
    pub fn Ok() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::OK)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn Created() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::CREATED)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn Accepted() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::ACCEPTED)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn NoContent() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::NO_CONTENT)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn BadRequest() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::BAD_REQUEST)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn Unauthorized() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::UNAUTHORIZED)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn Forbidden() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::FORBIDDEN)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn NotFound() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::NOT_FOUND)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn MethodNotAllowed() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::METHOD_NOT_ALLOWED)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn Conflict() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::CONFLICT)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn UnprocessableEntity() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::UNPROCESSABLE_ENTITY)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn InternalServerError() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::INTERNAL_SERVER_ERROR)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn NotImplemented() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::NOT_IMPLEMENTED)
    }

    #[allow(non_snake_case)]
    #[inline]
    pub fn BadGateway() -> HttpResponseBuilder {
        HttpResponseBuilder::new(StatusCode::BAD_GATEWAY)
    }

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
