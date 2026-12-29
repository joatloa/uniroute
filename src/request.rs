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
    net::SocketAddr,
    sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use cookie::Cookie;
use http::{
    Method, Uri, Version,
    header::{CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, HeaderMap},
    uri::{Authority, Scheme},
};

use crate::Extensions;

// -------------------- Request Head --------------------

/// Represents the metadata associated with an incoming HTTP request.
///
/// `RequestHead` contains the HTTP method, URI, version, headers, and
/// optional peer address. It does not contain the request body.
///
/// The fields are public so adapters can construct and populate a request
/// head directly.
///
/// # Example
///
/// ```
/// use http::{Method, Uri, Version, header::HeaderMap};
/// use uniroute::RequestHead;
///
/// let head = RequestHead {
///     method: Method::GET,
///     uri: Uri::from_static("/users"),
///     version: Version::HTTP_11,
///     headers: HeaderMap::new(),
///     peer_addr: None,
/// };
/// ```
#[derive(Debug, Clone)]
pub struct RequestHead {
    /// The HTTP method of the request.
    pub method: Method,

    /// The request URI.
    ///
    /// The URI may contain the request path, query string, authority,
    /// and scheme, depending on the request target and adapter.
    pub uri: Uri,

    /// The HTTP version used by the request.
    pub version: Version,

    /// The headers received with the request.
    pub headers: HeaderMap,

    /// The address of the peer that established the connection.
    ///
    /// This is `None` when the underlying adapter does not provide
    /// the peer address.
    pub peer_addr: Option<SocketAddr>,
}

impl Default for RequestHead {
    fn default() -> Self {
        Self {
            method: Method::default(),
            uri: Uri::default(),
            version: Version::HTTP_11,
            headers: HeaderMap::new(),
            peer_addr: None,
        }
    }
}

impl RequestHead {
    /// Returns the request headers.
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// Returns mutable access to the request headers.
    pub fn headers_mut(&mut self) -> &mut HeaderMap {
        &mut self.headers
    }
}

// -------------------- Connection Info --------------------

/// What the server knows about the connection that a request arrived on.
///
/// Every adapter provides one, which [`HttpRequest::connection_info`] returns.
/// It describes the direct connection only: a reverse proxy's `Forwarded` and
/// `X-Forwarded-*` headers are never taken into account, since only the
/// application knows whether it can trust them.
///
/// # Example
///
/// ```
/// use uniroute::ConnectionInfo;
///
/// let connection = ConnectionInfo::new()
///     .with_scheme(http::uri::Scheme::HTTPS)
///     .with_peer_addr("203.0.113.7:52114".parse().unwrap());
/// assert_eq!(connection.scheme, Some(http::uri::Scheme::HTTPS));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectionInfo {
    /// Whether the connection uses `http` or `https`, if the server says.
    pub scheme: Option<Scheme>,

    /// The address that the server listens on, which can be a wildcard such as
    /// `0.0.0.0`.
    pub local_addr: Option<SocketAddr>,

    /// The address of the peer that established the connection.
    pub peer_addr: Option<SocketAddr>,
}

impl ConnectionInfo {
    /// Creates a value that knows nothing about the connection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the scheme.
    pub fn with_scheme(mut self, scheme: Scheme) -> Self {
        self.scheme = Some(scheme);
        self
    }

    /// Sets the address that the server listens on.
    pub fn with_local_addr(mut self, address: SocketAddr) -> Self {
        self.local_addr = Some(address);
        self
    }

    /// Sets the address of the peer.
    pub fn with_peer_addr(mut self, address: SocketAddr) -> Self {
        self.peer_addr = Some(address);
        self
    }
}

// -------------------- HTTP Request --------------------

/// Represents an incoming HTTP request.
///
/// `HttpRequest` provides access to the HTTP request head, matched route
/// parameters, request-scoped extensions, and shared application data.
///
/// Cloning an `HttpRequest` creates another handle to the same underlying
/// request state. Changes to route parameters or request extensions are
/// therefore visible through all clones of the request.
///
/// The request head is immutable after the request is created. Middleware
/// can inspect its metadata but cannot modify it through `HttpRequest`.
///
/// The request body is managed separately through
/// [`Payload`](crate::types::Payload) and is made available to extractors
/// during handler execution.
///
/// # Request data
///
/// - **Request head** contains the HTTP method, URI, version, headers,
///   and optional peer address.
/// - **Route parameters** contain the values captured when matching the
///   route. They can be inspected or modified through the route-parameter
///   accessors.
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
/// The request head is immutable, while route parameters and
/// request-scoped extensions use read-write locks so they can be accessed
/// and modified through shared request handles.
#[derive(Debug)]
struct HttpRequestInner {
    /// Immutable HTTP request metadata.
    head: RequestHead,

    /// Typed values associated with this request.
    extensions: RwLock<Extensions>,

    /// Application-wide data shared with the router.
    app_data: Arc<Extensions>,

    /// Parameters captured during route matching.
    match_info: RwLock<HashMap<String, String>>,

    /// The registered route pattern matched by this request.
    match_pattern: RwLock<Option<Arc<str>>>,

    /// The registered route pattern that the path belongs to, found before
    /// router middleware runs.
    route_pattern: OnceLock<Arc<str>>,
}

impl HttpRequest {
    /// Creates a new request that is not matched yet.
    #[cfg(any(feature = "actix", feature = "axum", feature = "rocket", test))]
    pub(crate) fn new(
        head: RequestHead,
        app_data: Arc<Extensions>,
        extensions: Extensions,
    ) -> Self {
        Self::from_parts(head, app_data, extensions, HashMap::new(), None)
    }

    /// Creates a new request from all of its components.
    ///
    /// This constructor allows callers such as the testing utilities to
    /// start a request with existing extensions, match information, and a
    /// matched route pattern. Router dispatch normally populates the last
    /// two when a route matches.
    pub(crate) fn from_parts(
        head: RequestHead,
        app_data: Arc<Extensions>,
        extensions: Extensions,
        match_info: HashMap<String, String>,
        match_pattern: Option<Arc<str>>,
    ) -> Self {
        Self {
            inner: Arc::new(HttpRequestInner {
                head,
                extensions: RwLock::new(extensions),
                app_data,
                match_info: RwLock::new(match_info),
                match_pattern: RwLock::new(match_pattern),
                route_pattern: OnceLock::new(),
            }),
        }
    }

    // ----- Request head

    /// Returns the request head.
    ///
    /// The request head contains the HTTP method, URI, version, headers,
    /// and optional peer address.
    ///
    /// The returned reference provides read-only access to the metadata.
    pub fn head(&self) -> &RequestHead {
        &self.inner.head
    }

    // ----- Request metadata

    /// Returns the HTTP method of the request.
    pub fn method(&self) -> &Method {
        &self.inner.head.method
    }

    /// Returns the request URI.
    ///
    /// The URI contains the request target, including its path, optional
    /// query string, and optional authority and scheme components.
    pub fn uri(&self) -> &Uri {
        &self.inner.head.uri
    }

    /// Returns the HTTP version used by the request.
    pub fn version(&self) -> Version {
        self.inner.head.version
    }

    /// Returns the request headers.
    ///
    /// The returned header map provides read-only access to the headers
    /// received with the request.
    pub fn headers(&self) -> &HeaderMap {
        &self.inner.head.headers
    }

    /// Returns the address of the peer that established the connection.
    ///
    /// Returns `None` when the underlying adapter does not provide
    /// the peer address.
    pub fn peer_addr(&self) -> Option<SocketAddr> {
        self.inner.head.peer_addr
    }

    /// Returns the path component of the request URI.
    ///
    /// The returned path does not include the query string.
    pub fn path(&self) -> &str {
        self.inner.head.uri.path()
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
        self.inner.head.uri.query().unwrap_or_default()
    }

    /// Returns the host of the request, including the port if there is one.
    ///
    /// The URI authority takes precedence over the `Host` header.
    /// If the URI does not contain an authority, the `Host` header is
    /// used when its value is valid UTF-8.
    ///
    /// Returns `None` when neither source provides a usable host.
    pub fn host(&self) -> Option<&str> {
        self.inner
            .head
            .uri
            .authority()
            .map(|authority| {
                // The `Host` header has no credentials, so they are left out here too.
                let authority = authority.as_str();
                authority
                    .rsplit_once('@')
                    .map_or(authority, |(_, host)| host)
            })
            .or_else(|| {
                self.inner
                    .head
                    .headers
                    .get(HOST)
                    .and_then(|value| value.to_str().ok())
            })
    }

    /// Returns the host and the port of the request.
    ///
    /// Unlike [`host`](Self::host), the result has the same form wherever it
    /// comes from: the URI's authority, or else the `Host` header. The port is
    /// `None` if the client did not send one, which means the scheme's default.
    ///
    /// Returns `None` when neither source provides a valid host. The value is
    /// chosen by the client, so do not trust it without checking it.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::HttpRequest;
    ///
    /// fn port(request: &HttpRequest) -> Option<u16> {
    ///     request.authority()?.port_u16()
    /// }
    /// ```
    pub fn authority(&self) -> Option<Authority> {
        let head = &self.inner.head;
        let authority = match head.uri.authority() {
            Some(authority) => authority.clone(),
            None => Authority::try_from(head.headers.get(HOST)?.as_bytes()).ok()?,
        };

        // Neither source may contain credentials.
        (!authority.host().is_empty() && !authority.as_str().contains('@')).then_some(authority)
    }

    /// Returns what the server knows about the connection.
    ///
    /// The adapters provide it as a request extension of type
    /// [`ConnectionInfo`]. What they do not know is taken from the request head:
    /// the peer address, and the scheme of the URI.
    pub fn connection_info(&self) -> ConnectionInfo {
        let head = &self.inner.head;
        let mut connection = self.extension::<ConnectionInfo>().unwrap_or_default();
        connection.scheme = connection.scheme.or_else(|| head.uri.scheme().cloned());
        connection.peer_addr = connection.peer_addr.or(head.peer_addr);

        connection
    }

    /// Returns the scheme of the request URI, if available.
    ///
    /// Requests usually have none on HTTP/1.1. Use
    /// [`connection_info`](Self::connection_info) for the connection's scheme.
    ///
    /// Examples include `http` and `https`. Returns `None` when the URI
    /// does not contain a scheme.
    pub fn scheme(&self) -> Option<&str> {
        self.inner.head.uri.scheme_str()
    }

    /// Returns whether the request uses HTTPS.
    ///
    /// This checks only the URI scheme and performs a case-insensitive
    /// comparison against `https`. It does not inspect the underlying TLS
    /// connection or proxy headers. Adapters commonly provide origin-form
    /// request URIs without a scheme, in which case this method returns
    /// `false` even when the external connection used HTTPS.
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
            .head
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
            .head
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
    /// Values are percent-decoded after matching, so they can contain a `/`.
    /// A value that does not decode to valid UTF-8 is left encoded.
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

    /// Returns a percent-decoded route parameter by name.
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

    // ----- Route matching

    /// Returns the registered route pattern matched by this request.
    ///
    /// For example, if the registered route is `/users/{id}` and the
    /// request path is `/users/42`, this method returns
    /// `Some("/users/{id}".to_string())`.
    ///
    /// Returns `None` when no registered route has been matched.
    pub fn match_pattern(&self) -> Option<String> {
        self.inner
            .match_pattern
            .read()
            .expect("request match_pattern lock poisoned")
            .as_deref()
            .map(str::to_owned)
    }

    /// Sets the matched route pattern.
    ///
    /// This is called internally by the request dispatcher.
    pub(crate) fn set_match_pattern(&self, pattern: Arc<str>) {
        *self
            .inner
            .match_pattern
            .write()
            .expect("request match_pattern lock poisoned") = Some(pattern);
    }

    /// Returns the registered route pattern that the request path belongs to.
    ///
    /// Unlike [`match_pattern`](Self::match_pattern), this is already known in
    /// router middleware, which runs before the request is dispatched. That
    /// makes it suitable for grouping requests by route, for example in rate
    /// limits or metrics, where raw paths would create a group per parameter.
    ///
    /// The method is not considered, so a request that is about to receive a
    /// `405` has a pattern too. Returns `None` when no registered route has
    /// this path, which includes the built-in OpenAPI routes.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::HttpRequest;
    ///
    /// fn metric_label(request: &HttpRequest) -> &str {
    ///     request.route_pattern().unwrap_or("unknown")
    /// }
    /// ```
    pub fn route_pattern(&self) -> Option<&str> {
        self.inner.route_pattern.get().map(|pattern| &**pattern)
    }

    /// Records the pattern that the path belongs to.
    pub(crate) fn set_route_pattern(&self, pattern: Arc<str>) {
        // The path never changes, so neither does the first answer.
        let _ = self.inner.route_pattern.set(pattern);
    }

    // ----- Cookies

    /// Returns all cookies in the request.
    ///
    /// Cookie values are percent-decoded before being returned.
    /// Invalid cookie entries are ignored.
    pub fn cookies(&self) -> Vec<Cookie<'static>> {
        self.parse_cookies(true)
    }

    /// Returns all cookies in the request without percent-decoding.
    ///
    /// Invalid cookie entries are ignored.
    pub fn cookies_raw(&self) -> Vec<Cookie<'static>> {
        self.parse_cookies(false)
    }

    /// Returns a cookie by name.
    ///
    /// The cookie value is percent-decoded before being returned.
    /// Returns `None` if the cookie does not exist or cannot be parsed.
    pub fn cookie(&self, name: &str) -> Option<Cookie<'static>> {
        self.cookies()
            .into_iter()
            .find(|cookie| cookie.name() == name)
    }

    /// Returns a cookie by name without percent-decoding its value.
    ///
    /// Returns `None` if the cookie does not exist or cannot be parsed.
    pub fn cookie_raw(&self, name: &str) -> Option<Cookie<'static>> {
        self.cookies_raw()
            .into_iter()
            .find(|cookie| cookie.name() == name)
    }

    /// Parses the request's Cookie headers.
    ///
    /// When `decode` is `true`, cookie values are percent-decoded.
    fn parse_cookies(&self, decode: bool) -> Vec<Cookie<'static>> {
        let mut cookies = Vec::new();

        for header in self.headers().get_all(COOKIE).iter() {
            let Ok(value) = header.to_str() else {
                continue;
            };

            if decode {
                cookies.extend(
                    Cookie::split_parse_encoded(value)
                        .filter_map(Result::ok)
                        .map(Cookie::into_owned),
                );
            } else {
                cookies.extend(
                    Cookie::split_parse(value)
                        .filter_map(Result::ok)
                        .map(Cookie::into_owned),
                );
            }
        }

        cookies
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

    // ----- Application data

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
