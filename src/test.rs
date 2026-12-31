//! Utilities for testing routers.
//!
//! [`TestRequest`] builds a request and [`call_service`] sends it through
//! [`Router::handle`], the same entry point used by the server adapters.
//! Router middleware, hooks, route matching, endpoint middleware,
//! extractors, handlers, and error handling all run exactly as they do in
//! production.
//!
//! Application data is taken from the router passed to [`call_service`];
//! it is not registered on the request.
//!
//! # Example
//!
//! ```
//! use uniroute::{
//!     Endpoint, Method, Router, StatusCode,
//!     extract::Data,
//!     test::{TestRequest, call_service},
//! };
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let router = Router::new()
//!     .app_data(String::from("hello"))
//!     .endpoint(
//!         Endpoint::path("/")
//!             .method(Method::GET)
//!             .handler(|data: Data<String>| async move { data.to_string() }),
//!     )?;
//!
//! let response = call_service(&router, TestRequest::get().uri("/")).await?;
//!
//! assert_eq!(response.status(), StatusCode::OK);
//! # Ok(())
//! # }
//! ```

use std::{collections::HashMap, net::SocketAddr};

use bytes::Bytes;
use http::{Method, Uri};
use http_body_util::{BodyExt, Full};
use serde::Serialize;
use serde_json::{Value, from_slice};

use crate::{
    ConnectionInfo, Extensions, HttpRequest, HttpResponse, Payload, RequestHead, Router,
    UnirouteError,
    header::{CONTENT_TYPE, HeaderValue, TryIntoHeaderPair},
};

// -------------------- Test Request --------------------

/// A builder for requests used in tests.
///
/// The builder stores the request head, extensions, and body. The body is
/// kept separately because Uniroute passes it as a [`Payload`] rather than
/// as part of [`HttpRequest`].
///
/// Invalid headers, URIs, or JSON values do not panic. The first error is
/// stored and returned by [`call_service`].
///
/// # Example
///
/// ```
/// use uniroute::test::TestRequest;
///
/// let request = TestRequest::post()
///     .uri("/users")
///     .insert_header(("x-request-id", "abc"))
///     .set_payload("body");
/// ```
#[derive(Debug)]
pub struct TestRequest {
    head: RequestHead,
    extensions: Extensions,
    body: Bytes,
    error: Option<UnirouteError>,
}

impl Default for TestRequest {
    /// Creates a `GET /` request.
    fn default() -> Self {
        Self {
            head: RequestHead {
                uri: Uri::from_static("/"),
                ..RequestHead::default()
            },
            extensions: Extensions::default(),
            body: Bytes::new(),
            error: None,
        }
    }
}

impl TestRequest {
    /// Creates a `GET /` request.
    pub fn get() -> Self {
        Self::default().method(Method::GET)
    }

    // ----- Methods

    /// Creates a `POST /` request.
    pub fn post() -> Self {
        Self::default().method(Method::POST)
    }

    /// Creates a `PUT /` request.
    pub fn put() -> Self {
        Self::default().method(Method::PUT)
    }

    /// Creates a `PATCH /` request.
    pub fn patch() -> Self {
        Self::default().method(Method::PATCH)
    }

    /// Creates a `DELETE /` request.
    pub fn delete() -> Self {
        Self::default().method(Method::DELETE)
    }

    /// Sets the HTTP method.
    pub fn method(mut self, method: Method) -> Self {
        self.head.method = method;
        self
    }

    // ----- Uri

    /// Sets the request URI, including any query string.
    ///
    /// An invalid URI is stored as an error and returned when the request
    /// is built.
    pub fn uri<U>(mut self, uri: U) -> Self
    where
        U: TryInto<Uri>,
        U::Error: std::error::Error + Send + Sync + 'static,
    {
        match uri.try_into() {
            Ok(uri) => self.head.uri = uri,
            Err(error) => self.set_error(UnirouteError::Internal(Box::new(error))),
        }

        self
    }

    // ----- Headers

    /// Inserts a header, replacing any existing values for the same name.
    ///
    /// An invalid header is stored as an error and returned when the
    /// request is built.
    pub fn insert_header<H>(mut self, header: H) -> Self
    where
        H: TryIntoHeaderPair,
    {
        match header.try_into_pair() {
            Ok((name, value)) => {
                self.head.headers.insert(name, value);
            }
            Err(error) => self.set_error(error),
        }

        self
    }

    /// Appends a header, preserving existing values for the same name.
    ///
    /// An invalid header is stored as an error and returned when the
    /// request is built.
    pub fn append_header<H>(mut self, header: H) -> Self
    where
        H: TryIntoHeaderPair,
    {
        match header.try_into_pair() {
            Ok((name, value)) => {
                self.head.headers.append(name, value);
            }
            Err(error) => self.set_error(error),
        }

        self
    }

    // ----- Connection

    /// Sets the address of the peer that sends the request.
    pub fn peer_addr(mut self, address: SocketAddr) -> Self {
        self.head.connection.peer_addr = Some(address);
        self
    }

    /// Describes the connection that the request arrives on, including the
    /// address of the peer.
    pub fn connection(mut self, connection: ConnectionInfo) -> Self {
        self.head.connection = connection;
        self
    }

    // ----- Extensions

    /// Inserts a request extension, replacing any value of the same type.
    ///
    /// Router middleware that runs later can add or replace extensions.
    pub fn extension<T: Send + Sync + 'static>(mut self, value: T) -> Self {
        self.extensions.insert(value);
        self
    }

    /// Sets the request body.
    pub fn set_payload(mut self, payload: impl Into<Bytes>) -> Self {
        self.body = payload.into();
        self
    }

    // ----- Payload

    /// Serializes a value as JSON, sets it as the request body, and sets
    /// the `Content-Type` header to `application/json`.
    ///
    /// A serialization failure is stored as
    /// [`UnirouteError::Serialization`] and returned when the request is
    /// built.
    pub fn set_json(mut self, value: impl Serialize) -> Self {
        match serde_json::to_vec(&value) {
            Ok(body) => {
                self.head
                    .headers
                    .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
                self.body = Bytes::from(body);
            }
            Err(error) => self.set_error(UnirouteError::Serialization(Box::new(error))),
        }

        self
    }

    // ----- Finish

    /// Builds the request head, extensions, and payload.
    ///
    /// [`call_service`] uses this method and then adds the router's
    /// application data to create the [`HttpRequest`]. Route parameters are
    /// left empty because the router populates them during matching.
    ///
    /// # Errors
    ///
    /// Returns the first error stored while building the request.
    fn into_request(self) -> Result<(RequestHead, Extensions, Payload), UnirouteError> {
        if let Some(error) = self.error {
            return Err(error);
        }

        let payload: Payload = Box::pin(Full::new(self.body).map_err(UnirouteError::from));

        Ok((self.head, self.extensions, payload))
    }

    fn set_error(&mut self, error: UnirouteError) {
        self.error.get_or_insert(error);
    }
}

// -------------------- Helpers --------------------

/// Sends a [`TestRequest`] through a router and returns the response.
///
/// The request is built, the router's application data is attached, and
/// the request is passed to [`Router::handle`]. No separate execution
/// pipeline is used.
///
/// A router that produces no response yields `404 Not Found`, matching the
/// server adapters.
///
/// # Errors
///
/// Returns an error if the request could not be built, or if request
/// processing fails and the router has no error handler configured.
///
/// # Example
///
/// ```
/// use uniroute::{
///     Endpoint, Method, Router, StatusCode,
///     test::{TestRequest, call_service},
/// };
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let router = Router::new().endpoint(
///     Endpoint::path("/health")
///         .method(Method::GET)
///         .handler(|| async { "OK" }),
/// )?;
///
/// let response = call_service(&router, TestRequest::get().uri("/health")).await?;
///
/// assert_eq!(response.status(), StatusCode::OK);
/// # Ok(())
/// # }
/// ```
pub async fn call_service(
    router: &Router,
    request: TestRequest,
) -> Result<HttpResponse, UnirouteError> {
    let (head, extensions, payload) = request.into_request()?;

    let request = HttpRequest::from_parts(
        head,
        router.inner.app_data.clone(),
        extensions,
        HashMap::new(),
        None,
    );

    match router.handle(request, payload).await? {
        Some(response) => Ok(response),
        None => Ok(HttpResponse::NotFound().finish()),
    }
}

/// Sends a request through a router and deserializes the response body as JSON.
///
/// This is a convenience wrapper around [`call_service`] and
/// [`read_body_json`].
///
/// # Errors
///
/// Returns an error if request processing, body collection, or JSON
/// deserialization fails.
pub async fn call_and_read_body_json(
    router: &Router,
    request: TestRequest,
) -> Result<Value, UnirouteError> {
    let response = call_service(router, request).await?;
    read_body_json(response).await
}

/// Sends a request through a router and collects the response body into bytes.
///
/// This is a convenience wrapper around [`call_service`] and [`read_body`].
///
/// # Errors
///
/// Returns an error if request processing or body collection fails.
pub async fn call_and_read_body(
    router: &Router,
    request: TestRequest,
) -> Result<Bytes, UnirouteError> {
    let response = call_service(router, request).await?;
    read_body(response).await
}

/// Collects the response body into bytes.
///
/// This consumes the response and discards its metadata.
///
/// # Errors
///
/// Returns an error if collecting the response body fails.
///
/// # Example
///
/// ```
/// use uniroute::{
///     Endpoint, Method, Router,
///     test::{TestRequest, call_service, read_body},
/// };
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let router = Router::new().endpoint(
///     Endpoint::path("/")
///         .method(Method::GET)
///         .handler(|| async { "Hello" }),
/// )?;
///
/// let response = call_service(&router, TestRequest::get()).await?;
/// let body = read_body(response).await?;
///
/// assert_eq!(body, "Hello");
/// # Ok(())
/// # }
/// ```
pub async fn read_body(response: HttpResponse) -> Result<Bytes, UnirouteError> {
    response
        .into_body()
        .collect()
        .await
        .map(|body| body.to_bytes())
}

/// Collects the response body and deserializes it as JSON.
///
/// # Errors
///
/// Returns an error if collecting the body or deserializing the JSON fails.
pub async fn read_body_json(response: HttpResponse) -> Result<Value, UnirouteError> {
    let body = read_body(response).await?;

    from_slice(&body).map_err(|error| UnirouteError::Deserialization(Box::new(error)))
}
