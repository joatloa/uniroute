use http::Method;

/// Errors that can occur while registering routes.
#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    /// An endpoint was registered without specifying any HTTP methods.
    #[error("route has no HTTP methods: {0}")]
    NoMethods(String),

    /// A route already has a handler registered for the given method.
    #[error("duplicate registration for method {method} and path {path}")]
    DuplicateMethod {
        /// The path of the duplicate method.
        path: String,
        /// The method of the duplicate method.
        method: Method,
    },

    /// An endpoint contains the same HTTP method more than once.
    #[error("duplicate method {method} in endpoint for path {path}")]
    DuplicateMethodInEndpoint {
        /// The path of the endpoint.
        path: String,
        /// The duplicated HTTP method.
        method: Method,
    },

    /// The route pattern could not be registered with the underlying router.
    #[error("route registration failed: {0}")]
    Matchit(#[from] matchit::InsertError),
}
