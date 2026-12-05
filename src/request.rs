use std::{
    cell::{Ref, RefCell, RefMut},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
};

use http::{
    Method, Uri, Version,
    header::{CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap},
    request::Parts,
};

use crate::{Extensions, types::SharedAppData};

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
/// - **Extensions** store request-scoped values that can be shared between
///   middleware, hooks, and handlers. They can be modified through
///   [`extensions_mut`](Self::extensions_mut).
/// - **Application data** provides access to values shared across requests.
///
/// Application data is stored behind an `Arc`, allowing handlers to access
/// shared state without taking ownership of the underlying value.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    inner: Rc<HttpRequestInner>,
}

#[derive(Debug)]
struct HttpRequestInner {
    parts: Parts,
    extensions: RefCell<Extensions>,
    shared_app_data: Arc<SharedAppData>,
    app_data: Rc<Extensions>,
    match_info: RefCell<HashMap<String, String>>,
}

impl HttpRequest {
    /// Creates a new request from its HTTP parts, application data,
    /// and matched route parameters.
    ///
    /// This constructor is internal because requests are created by
    /// Uniroute's request-processing pipeline.
    pub(crate) fn new(
        parts: Parts,
        shared_app_data: Arc<SharedAppData>,
        app_data: Rc<Extensions>,
        match_info: HashMap<String, String>,
    ) -> Self {
        Self {
            inner: Rc::new(HttpRequestInner {
                parts,
                extensions: RefCell::new(Extensions::default()),
                shared_app_data,
                app_data,
                match_info: RefCell::new(match_info),
            }),
        }
    }

    // ----- Request metadata

    /// Returns the HTTP method of the request.
    pub fn method(&self) -> &Method {
        &self.inner.parts.method
    }

    /// Returns the request URI.
    pub fn uri(&self) -> &Uri {
        &self.inner.parts.uri
    }

    /// Returns the HTTP version used by the request.
    pub fn version(&self) -> Version {
        self.inner.parts.version
    }

    /// Returns the request headers.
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
    pub fn query_string(&self) -> &str {
        self.inner.parts.uri.query().unwrap_or_default()
    }

    /// Returns the host of the request.
    ///
    /// The URI authority takes precedence over the Host header.
    /// Returns `None` when neither is available.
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
    pub fn scheme(&self) -> Option<&str> {
        self.inner.parts.uri.scheme_str()
    }

    /// Returns whether the request uses HTTPS.
    pub fn is_secure(&self) -> bool {
        self.scheme()
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https"))
    }

    /// Returns the request Content-Type header, if valid UTF-8.
    pub fn content_type(&self) -> Option<&str> {
        self.inner
            .parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
    }

    /// Returns the request Content-Length, if present and valid.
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
    /// The returned borrow provides read-only access to the shared route
    /// parameters. Changes made through [`match_info_mut`](Self::match_info_mut)
    /// are visible through all clones of this request.
    pub fn match_info(&self) -> Ref<'_, HashMap<String, String>> {
        self.inner.match_info.borrow()
    }

    /// Returns mutable access to the parameters captured when matching
    /// the request route.
    ///
    /// Changes are shared with all clones of this request and are visible
    /// to subsequent middleware, hooks, and extractors.
    pub fn match_info_mut(&self) -> RefMut<'_, HashMap<String, String>> {
        self.inner.match_info.borrow_mut()
    }

    /// Returns a route parameter by name.
    ///
    /// Returns `None` when the parameter does not exist.
    pub fn param(&self, name: &str) -> Option<String> {
        self.inner.match_info.borrow().get(name).cloned()
    }

    // ----- Request extensions

    /// Returns the request-scoped extensions.
    ///
    /// Extensions store typed values associated with this request. They can
    /// be shared between middleware, hooks, and handlers.
    ///
    /// The returned borrow provides read-only access. Use
    /// [`extensions_mut`](Self::extensions_mut) to insert, modify, or remove
    /// values.
    ///
    /// Changes to extensions are visible through all clones of this request.
    pub fn extensions(&self) -> Ref<'_, Extensions> {
        self.inner.extensions.borrow()
    }

    /// Returns mutable access to the request-scoped extensions.
    ///
    /// Middleware, hooks, and handlers can use this method to attach values
    /// that later processing stages can retrieve.
    ///
    /// Changes are visible through all clones of this request.
    pub fn extensions_mut(&self) -> RefMut<'_, Extensions> {
        self.inner.extensions.borrow_mut()
    }

    /// Returns a cloned request extension of type `T`, if registered.
    ///
    /// Unlike [`extensions`](Self::extensions), this method does not expose
    /// a borrow of the extension storage. The stored value must implement
    /// `Clone`.
    pub fn extension<T: Clone + 'static>(&self) -> Option<T> {
        self.inner.extensions.borrow().get::<T>().cloned()
    }

    // ----- Application Data

    /// Returns shared application data of type `T`, if registered.
    ///
    /// Shared application data is reference-counted using `Arc`.
    pub fn shared_data<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.inner.shared_app_data.get_cloned::<T>()
    }

    /// Returns worker-local application data of type `T`, if registered.
    ///
    /// Worker-local application data is reference-counted using `Rc`.
    pub fn local_data<T: 'static>(&self) -> Option<Rc<T>> {
        self.inner.app_data.get::<Rc<T>>().cloned()
    }

    /// Returns shared application data of type `T`.
    ///
    /// Panics when no shared application data of type `T` is registered.
    pub fn expect_shared_data<T: Send + Sync + 'static>(&self) -> Arc<T> {
        self.shared_data::<T>()
            .expect("Shared application data was not registered")
    }

    /// Returns worker-local application data of type `T`.
    ///
    /// Panics when no worker-local application data of type `T` is registered.
    pub fn expect_local_data<T: 'static>(&self) -> Rc<T> {
        self.local_data::<T>()
            .expect("Local application data was not registered")
    }
}
