//! HTTP request representation and accessors.
//!
//! This module provides [`HttpRequest`], Uniroute's shared representation
//! of an incoming HTTP request.
//!
//! A request exposes its HTTP metadata, matched route parameters,
//! request-scoped extensions, and application data. Its body is managed
//! separately through [`Payload`](crate::types::Payload).
//!
//! Cloning an [`HttpRequest`] creates another handle to the same underlying
//! request state. Consequently, changes to route parameters and request
//! extensions are visible through all clones.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use http::{
    Method, Uri, Version,
    header::{CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap},
    request::Parts,
};

use crate::Extensions;

/// Represents an incoming HTTP request.
///
/// `HttpRequest` provides access to the request's HTTP metadata, matched
/// route parameters, request-scoped extensions, and shared application data.
///
/// Cloning an `HttpRequest` creates another handle to the same underlying
/// request state. Changes to route parameters or request extensions are
/// therefore visible through all clones of the request.
///
/// The request's HTTP metadata (method, URI, version, and headers) is
/// immutable after the request is created. Middleware can inspect this
/// metadata but cannot modify it through `HttpRequest`.
///
/// The request body is managed separately through
/// [`Payload`](crate::types::Payload) and is made available to extractors
/// during handler execution.
///
/// # Request data
///
/// - **Request metadata** contains the HTTP method, URI, version, and headers.
///   This metadata is immutable.
/// - **Route parameters** contain the values captured when matching the route.
///   They can be inspected or modified through the route-parameter accessors.
/// - **Request extensions** store typed, request-scoped values that can be
///   shared between middleware, hooks, and handlers.
/// - **Application data** provides access to values shared across requests.
///
/// Application data is stored behind an `Arc`, allowing handlers to access
/// shared state without taking ownership of the underlying value.
///
/// # Example
///
/// ```
/// use uniroute::HttpRequest;
///
/// fn inspect_request(request: &HttpRequest) {
///     println!("Method: {}", request.method());
///     println!("Path: {}", request.path());
///     println!("Host: {:?}", request.host());
/// }
/// ```
#[derive(Debug, Clone)]
pub struct HttpRequest {
    inner: Arc<HttpRequestInner>,
}

/// The shared internal state of an [`HttpRequest`].
///
/// HTTP metadata is stored directly, while route parameters and
/// request-scoped extensions use read-write locks so they can be accessed
/// and modified through shared request handles.
#[derive(Debug)]
struct HttpRequestInner {
    /// Immutable HTTP request metadata.
    parts: Parts,

    /// Typed values associated with this request.
    extensions: RwLock<Extensions>,

    /// Application-wide data shared with the router.
    app_data: Arc<Extensions>,

    /// Parameters captured during route matching.
    match_info: RwLock<HashMap<String, String>>,
}

impl HttpRequest {
    /// Creates a new request from its HTTP parts, application data,
    /// and matched route parameters.
    ///
    /// The request starts with an empty set of request-scoped extensions.
    ///
    /// This constructor is internal because requests are created by
    /// Uniroute's request-processing pipeline.
    pub(crate) fn new(
        parts: Parts,
        app_data: Arc<Extensions>,
        match_info: HashMap<String, String>,
    ) -> Self {
        Self {
            inner: Arc::new(HttpRequestInner {
                parts,
                extensions: RwLock::new(Extensions::default()),
                app_data,
                match_info: RwLock::new(match_info),
            }),
        }
    }

    // ----- Request metadata

    /// Returns the HTTP method of the request.
    ///
    /// The returned reference points to the immutable method stored
    /// in the request.
    pub fn method(&self) -> &Method {
        &self.inner.parts.method
    }

    /// Returns the request URI.
    ///
    /// The URI contains the request target, including its path, optional
    /// query string, and optional authority and scheme components.
    pub fn uri(&self) -> &Uri {
        &self.inner.parts.uri
    }

    /// Returns the HTTP version used by the request.
    pub fn version(&self) -> Version {
        self.inner.parts.version
    }

    /// Returns the request headers.
    ///
    /// The returned header map provides read-only access to the headers
    /// received with the request.
    pub fn headers(&self) -> &HeaderMap {
        &self.inner.parts.headers
    }

    /// Returns the path component of the request URI.
    ///
    /// The returned path does not include the query string.
    pub fn path(&self) -> &str {
        self.inner.parts.uri.path()
    }

    /// Returns the query string of the request URI.
    ///
    /// The returned string does not include the leading `?`.
    /// Returns an empty string when the URI has no query string.
    ///
    /// # Example
    ///
    /// For a request URI of `/search?q=rust`, this method returns
    /// `q=rust`.
    pub fn query_string(&self) -> &str {
        self.inner.parts.uri.query().unwrap_or_default()
    }

    /// Returns the host of the request.
    ///
    /// The URI authority takes precedence over the `Host` header.
    /// If the URI does not contain an authority, the `Host` header is
    /// used when its value is valid UTF-8.
    ///
    /// Returns `None` when neither source provides a usable host.
    pub fn host(&self) -> Option<&str> {
        self.inner
            .parts
            .uri
            .authority()
            .map(|authority| authority.host())
            .or_else(|| {
                self.inner
                    .parts
                    .headers
                    .get(HOST)
                    .and_then(|value| value.to_str().ok())
            })
    }

    /// Returns the scheme of the request URI, if available.
    ///
    /// Examples include `http` and `https`. Returns `None` when the URI
    /// does not contain a scheme.
    pub fn scheme(&self) -> Option<&str> {
        self.inner.parts.uri.scheme_str()
    }

    /// Returns whether the request uses HTTPS.
    ///
    /// This checks the URI scheme and performs a case-insensitive
    /// comparison against `https`. Returns `false` when no scheme
    /// is available.
    pub fn is_secure(&self) -> bool {
        self.scheme()
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https"))
    }

    /// Returns the request `Content-Type` header, if valid UTF-8.
    ///
    /// Returns `None` when the header is absent or cannot be represented
    /// as a valid UTF-8 string.
    pub fn content_type(&self) -> Option<&str> {
        self.inner
            .parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
    }

    /// Returns the request `Content-Length`, if present and valid.
    ///
    /// The header value must be valid UTF-8 and parse as an unsigned
    /// 64-bit integer. Returns `None` if the header is absent or invalid.
    pub fn content_length(&self) -> Option<u64> {
        self.inner
            .parts
            .headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
    }

    // ----- Route parameters

    /// Returns the parameters captured when matching the request route.
    ///
    /// Each parameter is stored as a key-value pair, where the key is the
    /// parameter name and the value is the corresponding path segment.
    ///
    /// The returned read guard provides read-only access to the shared
    /// route parameters. Changes made through
    /// [`match_info_mut`](Self::match_info_mut) are visible through all
    /// clones of this request.
    ///
    /// The read lock remains held for the lifetime of the returned guard.
    ///
    /// # Panics
    ///
    /// Panics if the route-parameter lock has been poisoned.
    pub fn match_info(&self) -> RwLockReadGuard<'_, HashMap<String, String>> {
        self.inner
            .match_info
            .read()
            .expect("request match_info lock poisoned")
    }

    /// Returns mutable access to the parameters captured when matching
    /// the request route.
    ///
    /// Changes are shared with all clones of this request and are visible
    /// to subsequent middleware, hooks, and extractors.
    ///
    /// The write lock remains held for the lifetime of the returned guard.
    ///
    /// # Panics
    ///
    /// Panics if the route-parameter lock has been poisoned.
    pub fn match_info_mut(&self) -> RwLockWriteGuard<'_, HashMap<String, String>> {
        self.inner
            .match_info
            .write()
            .expect("request match_info lock poisoned")
    }

    /// Returns a route parameter by name.
    ///
    /// The returned value is cloned from the shared parameter map.
    /// Returns `None` when the parameter does not exist.
    ///
    /// # Panics
    ///
    /// Panics if the route-parameter lock has been poisoned.
    pub fn param(&self, name: &str) -> Option<String> {
        self.inner
            .match_info
            .read()
            .expect("request match_info lock poisoned")
            .get(name)
            .cloned()
    }

    // ----- Request extensions

    /// Returns the request-scoped extensions.
    ///
    /// Extensions store typed values associated with this request. They can
    /// be shared between middleware, hooks, and handlers.
    ///
    /// The returned read guard provides read-only access. Use
    /// [`extensions_mut`](Self::extensions_mut) to insert, modify, or remove
    /// values.
    ///
    /// Changes to extensions are visible through all clones of this request.
    /// The read lock remains held for the lifetime of the returned guard.
    ///
    /// # Panics
    ///
    /// Panics if the request-extension lock has been poisoned.
    pub fn extensions(&self) -> RwLockReadGuard<'_, Extensions> {
        self.inner
            .extensions
            .read()
            .expect("request extensions lock poisoned")
    }

    /// Returns mutable access to the request-scoped extensions.
    ///
    /// Middleware, hooks, and handlers can use this method to attach values
    /// that later processing stages can retrieve.
    ///
    /// Changes are visible through all clones of this request. The write
    /// lock remains held for the lifetime of the returned guard.
    ///
    /// # Panics
    ///
    /// Panics if the request-extension lock has been poisoned.
    pub fn extensions_mut(&self) -> RwLockWriteGuard<'_, Extensions> {
        self.inner
            .extensions
            .write()
            .expect("request extensions lock poisoned")
    }

    /// Returns a cloned request extension of type `T`, if registered.
    ///
    /// This is a convenience accessor for retrieving an owned copy of
    /// an extension without exposing the extension storage or its lock.
    ///
    /// The stored value must implement `Clone`. Returns `None` when
    /// no value of type `T` is registered.
    ///
    /// # Panics
    ///
    /// Panics if the request-extension lock has been poisoned.
    pub fn extension<T: Clone + 'static>(&self) -> Option<T> {
        self.inner
            .extensions
            .read()
            .expect("request extensions lock poisoned")
            .get::<T>()
            .cloned()
    }

    // ----- Application Data

    /// Returns shared application data of type `T`, if registered.
    ///
    /// Application data is shared across requests through the router's
    /// application-data store. The returned reference points to the
    /// value stored in that shared store.
    ///
    /// Unlike request extensions, application data is not specific
    /// to an individual request.
    pub fn app_data<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.inner.app_data.get::<T>()
    }

    /// Returns an owned `Arc` to application data of type `T`, if it exists.
    ///
    /// Unlike [`app_data`](Self::app_data), which returns a borrowed reference,
    /// this method clones the stored `Arc` so the value can be shared beyond
    /// the lifetime of the request borrow without cloning the underlying `T`.
    pub fn app_data_arc<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.inner.app_data.get_arc::<T>()
    }
}
