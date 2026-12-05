use std::{collections::HashMap, sync::Arc};

use http::{Method, Uri, Version, header::HeaderMap, request::Parts};

use crate::Extensions;

/// Represents an incoming HTTP request.
///
/// `HttpRequest` provides access to the request's HTTP metadata, matched
/// route parameters, request-scoped extensions, and shared application data.
///
/// The request body is managed separately through [`Payload`](crate::types::Payload)
/// and is made available to extractors during handler execution.
///
/// # Request data
///
/// - **Request metadata** contains the HTTP method, URI, version, and headers.
/// - **Route parameters** contain the values captured when matching the route.
/// - **Extensions** store request-scoped values that can be shared between
///   middleware, hooks, and handlers.
/// - **Application data** provides access to values shared across requests.
///
/// Application data is stored behind an `Arc`, allowing handlers to access
/// shared state without taking ownership of the underlying value.
pub struct HttpRequest {
    parts: Parts,
    extensions: Extensions,
    app_data: Arc<Extensions>,
    match_info: HashMap<String, String>,
}

impl HttpRequest {
    /// Creates a new request from its HTTP parts, application data,
    /// and matched route parameters.
    ///
    /// This constructor is internal because requests are created by
    /// Uniroute's request-processing pipeline.
    pub(crate) fn new(
        parts: Parts,
        app_data: Arc<Extensions>,
        match_info: HashMap<String, String>,
    ) -> Self {
        Self {
            parts,
            extensions: Extensions::default(),
            app_data,
            match_info,
        }
    }

    // ----- Request metadata -----

    /// Returns the HTTP method of the request.
    pub fn method(&self) -> &Method {
        &self.parts.method
    }

    /// Returns mutable access to the HTTP method.
    pub fn method_mut(&mut self) -> &mut Method {
        &mut self.parts.method
    }

    /// Returns the request URI.
    pub fn uri(&self) -> &Uri {
        &self.parts.uri
    }

    /// Returns mutable access to the request URI.
    pub fn uri_mut(&mut self) -> &mut Uri {
        &mut self.parts.uri
    }

    /// Returns the HTTP version used by the request.
    pub fn version(&self) -> Version {
        self.parts.version
    }

    /// Returns mutable access to the HTTP version.
    pub fn version_mut(&mut self) -> &mut Version {
        &mut self.parts.version
    }

    /// Returns the request headers.
    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }

    /// Returns mutable access to the request headers.
    pub fn headers_mut(&mut self) -> &mut HeaderMap {
        &mut self.parts.headers
    }

    /// Returns the path component of the request URI.
    ///
    /// The returned path does not include the query string.
    pub fn path(&self) -> &str {
        self.uri().path()
    }

    /// Returns the query string of the request URI.
    ///
    /// The returned string does not include the leading `?`.
    /// Returns an empty string when the URI has no query string.
    pub fn query_string(&self) -> &str {
        self.uri().query().unwrap_or_default()
    }

    // ----- Route parameters -----

    /// Returns the parameters captured when matching the request route.
    ///
    /// Each parameter is stored as a key-value pair, where the key is
    /// the parameter name and the value is the corresponding path segment.
    pub fn match_info(&self) -> &HashMap<String, String> {
        &self.match_info
    }

    /// Returns mutable access to the parameters captured when matching
    /// the request route.
    ///
    /// This allows request-processing code to modify the route parameters
    /// before they are accessed by later processing stages or extractors.
    pub fn match_info_mut(&mut self) -> &mut HashMap<String, String> {
        &mut self.match_info
    }

    // ----- Request extensions -----

    /// Returns the request-scoped extensions.
    ///
    /// Extensions can be used to store and retrieve typed values associated
    /// with this request.
    ///
    /// Use [`extensions_mut`](Self::extensions_mut) to insert, modify,
    /// or remove values.
    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Returns mutable access to the request-scoped extensions.
    ///
    /// This allows middleware, hooks, and other request-processing code
    /// to attach values that can later be retrieved from the request.
    pub fn extensions_mut(&mut self) -> &mut Extensions {
        &mut self.extensions
    }

    // ----- Application data -----

    /// Returns a shared application-data value of type `T`, if registered.
    ///
    /// Application data is shared across requests and stored behind an
    /// [`Arc`]. This method clones the `Arc`, allowing the caller to retain
    /// shared ownership of the value without cloning `T` itself.
    ///
    /// Returns `None` when no application data of type `T` is registered.
    ///
    /// # Example
    ///
    /// ```
    /// use std::sync::Arc;
    /// use uniroute::{Extensions, HttpRequest};
    ///
    /// // Application data is normally configured through the router.
    /// // This illustrates the type returned by app_data().
    /// let shared_value: Arc<String> = Arc::new("shared state".into());
    /// ```
    pub fn app_data<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.app_data.get::<Arc<T>>().cloned()
    }
}
