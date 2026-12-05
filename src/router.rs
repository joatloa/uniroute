use std::{collections::HashMap, future::Future, sync::Arc};

use http::{HeaderValue, Method, header::ALLOW};
use matchit::Router as PathRouter;
use serde_json::{Map, Value};
use utoipa::openapi::{Info, OpenApi, Paths};

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse,
    endpoint::OpenApiMetadata,
    error::UnirouteError,
    handler::{ErasedHandler, HandlerMatch},
    openapi::{openapi_method_name, openapi_operation},
    types::{BoxBody, OnRequest, OnRequestHandler, OnResponseHandler, Payload},
};

// -------------------- Route errors --------------------

/// Errors that can occur while registering routes.
#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    /// An endpoint was registered without specifying any HTTP methods.
    #[error("route has no HTTP methods: {0}")]
    NoMethods(String),

    /// A route already has a handler registered for the given method.
    #[error("duplicate registration for method {method} and path {path}")]
    DuplicateMethod {
        /// The path of the duplicate method
        path: String,
        /// The method of the duplicate method
        method: Method,
    },

    /// The route pattern could not be registered with the underlying router.
    #[error("route registration failed: {0}")]
    Matchit(#[from] matchit::InsertError),
}

// -------------------- Router --------------------

/// Stores registered routes and handles incoming HTTP requests.
///
/// A `Router` associates route paths with handlers registered for specific
/// HTTP methods. It also provides request and response hooks, shared
/// application data, and OpenAPI document generation.
///
/// Routes are registered using [`endpoint`](Self::endpoint) or
/// [`extend_endpoints`](Self::extend_endpoints). The router can then
/// process incoming requests through [`handle`](Self::handle).
///
/// # Request processing
///
/// Requests are processed in the following order:
///
/// 1. The optional on-request hook runs. It can modify the request and
///    payload or return a response immediately.
/// 2. The router matches the request path and HTTP method.
/// 3. The matched handler extracts its arguments and produces a response.
/// 4. The optional on-response hook processes the response.
///
/// If no route matches the request path, `handle` returns `Ok(None)`.
/// If the path matches but the method is not registered, it returns
/// a `405 Method Not Allowed` response with an `Allow` header.
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, Router, Method};
///
/// let router = Router::new()
///     .endpoint(
///         Endpoint::path("/hello")
///             .method(Method::GET)
///             .handler(|| async { "Hello, world!".to_string() })
///     )
///     .unwrap();
/// ```
#[derive(Default)]
pub struct Router {
    pub(crate) routes: PathRouter<HashMap<Method, Box<dyn ErasedHandler>>>,

    // OpenAPI metadata, stored per registered path and method.
    openapi_operations: Vec<(String, Method, OpenApiMetadata)>,

    pub(crate) extensions: Arc<Extensions>,

    pub(crate) on_request: Option<OnRequestHandler>,
    pub(crate) on_response: Option<OnResponseHandler>,
}

impl Router {
    /// Creates an empty router.
    ///
    /// The returned router has no registered routes, hooks, or application
    /// data.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new();
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes an incoming request and returns its response, if handled.
    ///
    /// The request and payload are first passed through the optional
    /// on-request hook. The router then matches the request path and method,
    /// invokes the corresponding handler, and finally runs the optional
    /// on-response hook.
    ///
    /// Returns:
    ///
    /// - `Ok(Some(response))` when a response was produced.
    /// - `Ok(None)` when no registered route matches the request path.
    /// - `Err(error)` when request processing fails.
    ///
    /// When a path matches but the requested HTTP method is not registered,
    /// a `405 Method Not Allowed` response is returned with an `Allow`
    /// header containing the methods registered for that path.
    ///
    /// An on-request hook can also return a response directly, short-circuiting
    /// route matching and handler execution.
    pub async fn handle(
        &self,
        mut request: HttpRequest,
        mut payload: Payload,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        // ----- On Request
        if let Some(on_request) = &self.on_request {
            match on_request(request, payload).await? {
                OnRequest::Request {
                    request: new_request,
                    payload: new_payload,
                } => {
                    request = new_request;
                    payload = new_payload;
                }

                OnRequest::Response(response) => {
                    return Ok(Some(response));
                }
            }
        }

        // ----- Endpoint
        let handler = match self.get_handler(&mut request) {
            HandlerMatch::Found(handler) => handler,
            HandlerMatch::NotFound => return Ok(None),
            HandlerMatch::MethodNotAllowed(methods) => {
                let allow = methods
                    .iter()
                    .map(Method::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");

                let value = HeaderValue::from_str(&allow)
                    .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

                return Ok(Some(
                    HttpResponse::MethodNotAllowed()
                        .insert_header(ALLOW, value)
                        .finish(),
                ));
            }
        };

        let response = handler.call(&request, &mut payload).await?;

        // ----- On Response
        match &self.on_response {
            Some(on_response) => Ok(Some(on_response(response, request).await?)),
            None => Ok(Some(response)),
        }
    }

    /// Finds the handler matching the request path and HTTP method.
    ///
    /// If the path matches, the captured route parameters are copied into
    /// the request before returning the handler.
    ///
    /// Returns `NotFound` when the path does not match, or
    /// `MethodNotAllowed` when the path matches but the requested method
    /// is not registered.
    fn get_handler(&self, request: &mut HttpRequest) -> HandlerMatch<'_> {
        let matched = match self.routes.at(request.path()) {
            Ok(matched) => matched,
            Err(_) => return HandlerMatch::NotFound,
        };

        let Some(handler) = matched.value.get(request.method()) else {
            let mut methods: Vec<_> = matched.value.keys().cloned().collect();
            methods.sort_unstable();

            return HandlerMatch::MethodNotAllowed(methods);
        };

        *request.match_info_mut() = matched
            .params
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();

        HandlerMatch::Found(handler.as_ref())
    }

    // ----- Hooks

    /// Registers an asynchronous hook that runs before route matching.
    ///
    /// The hook receives the incoming request and payload and must return
    /// an [`OnRequest`] outcome.
    ///
    /// It can:
    ///
    /// - Return `OnRequest::Request` with the request and payload to continue
    ///   normal processing.
    /// - Return `OnRequest::Response` to immediately produce a response
    ///   without matching a route or invoking a handler.
    ///
    /// Registering another on-request hook replaces the previously
    /// configured hook.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{OnRequest, Router};
    ///
    /// let router = Router::new().on_request(|request, payload| async move {
    ///     Ok(OnRequest::Request { request, payload })
    /// });
    /// ```
    pub fn on_request<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpRequest, Payload) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<OnRequest, UnirouteError>> + 'static,
    {
        self.on_request = Some(Box::new(move |request, payload| {
            Box::pin(handler(request, payload))
        }));

        self
    }

    /// Registers an asynchronous hook that runs after a handler produces
    /// a response.
    ///
    /// The hook receives the response and the request that produced it,
    /// and must return the response that should continue through the
    /// response pipeline.
    ///
    /// This hook runs only after a route handler has successfully produced
    /// a response. It is not called when route matching fails, the method
    /// is not allowed, or an on-request hook returns an early response.
    ///
    /// Registering another on-response hook replaces the previously
    /// configured hook.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{HttpResponse, Router};
    ///
    /// let router = Router::new().on_response(|response, _request| async move {
    ///     Ok(response)
    /// });
    /// ```
    pub fn on_response<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpResponse<BoxBody>, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + 'static,
    {
        self.on_response = Some(Box::new(move |response, request| {
            Box::pin(handler(response, request))
        }));

        self
    }

    // ----- Endpoint registration

    /// Registers an endpoint with the router.
    ///
    /// The endpoint must specify at least one HTTP method. Registering
    /// a method that already exists for the same path returns
    /// [`RouteError::DuplicateMethod`].
    ///
    /// Different HTTP methods can be registered for the same path.
    ///
    /// If the endpoint has no handler, it is not registered.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Router, Method};
    ///
    /// let router = Router::new()
    ///     .endpoint(
    ///         Endpoint::path("/users")
    ///             .method(Method::GET)
    ///             .handler(|| async { "List users".to_string() })
    ///     )
    ///     .unwrap();
    /// ```
    pub fn endpoint(mut self, endpoint: Endpoint) -> Result<Self, RouteError> {
        self.register_endpoint(endpoint)?;
        Ok(self)
    }

    /// Registers multiple endpoints with the router.
    ///
    /// Each endpoint is registered using the same rules as
    /// [`endpoint`](Self::endpoint). If any registration fails, the method
    /// returns the corresponding [`RouteError`].
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Router, Method};
    ///
    /// let endpoints = vec![
    ///     Endpoint::path("/users")
    ///         .method(Method::GET)
    ///         .handler(|| async { "List users".to_string() }),
    ///     Endpoint::path("/health")
    ///         .method(Method::GET)
    ///         .handler(|| async { "OK".to_string() }),
    /// ];
    ///
    /// let router = Router::new()
    ///     .extend_endpoints(endpoints)
    ///     .unwrap();
    /// ```
    pub fn extend_endpoints(mut self, endpoints: Vec<Endpoint>) -> Result<Self, RouteError> {
        for endpoint in endpoints {
            self.register_endpoint(endpoint)?;
        }

        Ok(self)
    }

    /// Registers an endpoint's handlers and OpenAPI metadata.
    ///
    /// Each configured method receives a clone of the endpoint's erased
    /// handler. OpenAPI metadata is recorded separately for each registered
    /// path and method.
    ///
    /// This method is internal; public registration is performed through
    /// [`endpoint`](Self::endpoint) and [`extend_endpoints`](Self::extend_endpoints).
    fn register_endpoint(&mut self, endpoint: Endpoint) -> Result<(), RouteError> {
        let path = endpoint.path;
        let methods = endpoint.options.methods;
        let open_api = endpoint.open_api;

        if methods.is_empty() {
            return Err(RouteError::NoMethods(path));
        }

        let Some(handler) = endpoint.handler else {
            return Ok(());
        };

        // Check for duplicate methods before mutating the route.
        if let Ok(matched) = self.routes.at(&path) {
            for method in &methods {
                if matched.value.contains_key(method) {
                    return Err(RouteError::DuplicateMethod {
                        path,
                        method: method.clone(),
                    });
                }
            }

            // Add the new methods to the existing route.
            let matched = self.routes.at_mut(&path).expect("route was just found");

            for method in &methods {
                matched.value.insert(method.clone(), handler.clone_box());
            }
        } else {
            // Register a new route.
            let route_methods = methods
                .iter()
                .cloned()
                .map(|method| (method, handler.clone_box()))
                .collect();

            self.routes.insert(path.clone(), route_methods)?;
        }

        // Record OpenAPI metadata only after successful route registration.
        if let Some(metadata) = open_api {
            for method in methods {
                self.openapi_operations
                    .push((path.clone(), method, metadata.clone()));
            }
        }

        Ok(())
    }

    // ----- OpenAPI

    /// Generates an OpenAPI document from the registered endpoint metadata.
    ///
    /// Only endpoints configured with [`Endpoint::open_api`] are included.
    /// Each registered path and supported HTTP method becomes an operation
    /// in the generated document.
    ///
    /// The supplied title and version are used to populate the document's
    /// OpenAPI information.
    ///
    /// Methods that are not supported by the OpenAPI method conversion
    /// helper are omitted.
    ///
    /// Returns a serialization error if the generated JSON cannot be
    /// converted into the corresponding `utoipa` OpenAPI structures.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, OpenApiMetadata, Router, Method};
    ///
    /// let metadata = OpenApiMetadata {
    ///     summary: Some("Check service health".into()),
    ///     ..Default::default()
    /// };
    ///
    /// let router = Router::new()
    ///     .endpoint(
    ///         Endpoint::path("/health")
    ///             .method(Method::GET)
    ///             .handler(|| async { "OK".to_string() })
    ///             .open_api(metadata)
    ///     )
    ///     .unwrap();
    ///
    /// let document = router.openapi("My API", "1.0.0").unwrap();
    /// ```
    pub fn openapi(
        &self,
        title: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<OpenApi, serde_json::Error> {
        let mut paths = Map::<String, Value>::new();

        for (path, method, metadata) in &self.openapi_operations {
            let Some(method_name) = openapi_method_name(method) else {
                continue;
            };

            let operation = openapi_operation(metadata)?;

            let path_item = paths
                .entry(path.clone())
                .or_insert_with(|| Value::Object(Map::new()));

            if let Some(path_item) = path_item.as_object_mut() {
                path_item.insert(method_name.to_string(), operation);
            }
        }

        let paths = serde_json::from_value::<Paths>(Value::Object(paths))?;

        Ok(OpenApi::new(Info::new(title.into(), version.into()), paths))
    }

    // ----- Application Data

    /// Registers application data shared across requests.
    ///
    /// The value is stored behind an `Arc` and can later be retrieved
    /// through [`HttpRequest::app_data`] or [`get_app_data`](Self::get_app_data).
    ///
    /// Application data must be `Send + Sync + 'static`.
    ///
    /// This method must be called before the router's application data
    /// is shared through an `Arc`. It will panic if the internal `Arc`
    /// has multiple strong references and therefore cannot be mutated
    /// exclusively.
    ///
    /// Registering another value of the same type replaces the previously
    /// stored value.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new()
    ///     .app_data(String::from("shared application state"));
    /// ```
    pub fn app_data<T: Send + Sync + 'static>(mut self, data: T) -> Self {
        Arc::get_mut(&mut self.extensions)
            .expect("cannot modify app data after sharing the router")
            .insert(Arc::new(data));

        self
    }

    /// Returns a reference to registered application data of type `T`.
    ///
    /// The returned reference points to the value stored inside its `Arc`.
    /// Unlike [`HttpRequest::app_data`], this method does not clone the `Arc`.
    ///
    /// Returns `None` if no value of type `T` has been registered.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new()
    ///     .app_data(String::from("shared state"));
    ///
    /// assert_eq!(
    ///     router.get_app_data::<String>().map(String::as_str),
    ///     Some("shared state")
    /// );
    /// ```
    pub fn get_app_data<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.extensions.get::<Arc<T>>().map(Arc::as_ref)
    }
}
