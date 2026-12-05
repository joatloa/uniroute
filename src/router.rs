use std::{collections::HashMap, future::Future, sync::Arc};

use http::{HeaderValue, Method, header::ALLOW};
use matchit::Router as PathRouter;
use serde_json::{Map, Value};
use utoipa::openapi::{Info, OpenApi, Paths};

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse, Next,
    endpoint::OpenApiMetadata,
    error::UnirouteError,
    handler::ErasedHandler,
    middleware::{ErasedMiddleware, MiddlewareFunction, compose, erase_middleware},
    openapi::{openapi_method_name, openapi_operation},
    types::{BoxBody, OnErrorHandler, OnRequest, OnRequestHandler, OnResponseHandler, Payload},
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

// -------------------- Registered routes --------------------

/// Stores the handler and middleware registered for a route and HTTP method.
///
/// Each HTTP method registered for an endpoint receives its own
/// `RegisteredRoute`, containing a clone of the endpoint's handler and
/// middleware chain.
struct RegisteredRoute {
    handler: Box<dyn ErasedHandler>,
    middlewares: Vec<Box<dyn ErasedMiddleware>>,
}

impl RegisteredRoute {
    /// Clones the handler and middleware chain stored in this route.
    ///
    /// The returned values can be moved into a request's execution pipeline
    /// without borrowing the route table. Middleware is cloned in registration
    /// order; composition determines the execution order.
    fn clone_parts(&self) -> (Box<dyn ErasedHandler>, Vec<Box<dyn ErasedMiddleware>>) {
        (
            self.handler.clone_box(),
            self.middlewares
                .iter()
                .map(|middleware| middleware.clone_box())
                .collect(),
        )
    }
}

// -------------------- Router --------------------

/// Router middleware runs before route matching. Endpoint middleware
/// runs after a route has been matched and before its handler.
///
/// Middleware at each level executes in registration order: the first
/// registered middleware runs first. Responses travel back through
/// the middleware chain in reverse order.
///
/// # Request processing
///
/// 1. Router middleware runs in registration order.
/// 2. The on-request hook runs.
/// 3. The router matches the request path and method.
/// 4. Endpoint middleware runs in registration order.
/// 5. The handler executes.
/// 6. The on-response hook runs after a successful handler response.
/// 7. Responses travel back through endpoint and router middleware.
///
/// Router middleware also receives 404 and 405 responses.
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, Method, Router};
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
    routes: Arc<PathRouter<HashMap<Method, RegisteredRoute>>>,

    openapi_operations: Vec<(String, Method, OpenApiMetadata)>,

    pub(crate) extensions: Arc<Extensions>,

    on_request: Option<OnRequestHandler>,
    on_response: Option<OnResponseHandler>,
    on_error: Option<OnErrorHandler>,

    middlewares: Vec<Box<dyn ErasedMiddleware>>,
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
    //// Router middleware runs first, followed by the on-request hook.
    /// The router then matches the request path and method, invokes endpoint
    /// middleware and the corresponding handler, and finally runs the
    /// on-response hook after a successful handler response.
    ///
    /// Returns:
    ///
    /// - `Ok(Some(response))` when request processing produces a response.
    /// - `Ok(None)` is reserved for compatibility and is not currently returned
    ///   by this implementation.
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
        request: HttpRequest,
        payload: Payload,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        let routes = Arc::clone(&self.routes);
        let on_request = self.on_request.clone();
        let on_response = self.on_response.clone();

        // The terminal continuation owns everything it needs. This allows
        // middleware futures to own their Next values without borrowing
        // the Router.
        let terminal: MiddlewareFunction = Box::new(move |request, payload| {
            Box::pin(dispatch(routes, on_request, on_response, request, payload))
        });

        let middlewares = self
            .middlewares
            .iter()
            .map(|middleware| middleware.clone_box())
            .collect();

        let next = compose(middlewares, terminal);

        let error_request = request.clone();

        match next(request, payload).await {
            Ok(response) => Ok(Some(response)),
            Err(error) => match &self.on_error {
                Some(handler) => {
                    let response = handler(error, error_request).await;
                    Ok(Some(response))
                }
                None => Err(error),
            },
        }
    }

    // ----- Middleware

    /// Registers middleware that runs before route matching.
    ///
    /// Router middleware can inspect the request, access or modify request
    /// extensions, short-circuit processing by returning a response, or pass
    /// the request to the next stage.
    ///
    /// The request's HTTP metadata is immutable. Middleware cannot rewrite
    /// the request method or URI through `HttpRequest`.
    ///
    /// Router middleware executes in registration order. The first registered
    /// middleware runs first and wraps the subsequent middleware.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{
    ///     HttpRequest, HttpResponse, Next, Payload, Router,
    ///     UnirouteError,
    /// };
    ///
    /// async fn logger(
    ///     request: HttpRequest,
    ///     payload: Payload,
    ///     next: Next,
    /// ) -> Result<HttpResponse, UnirouteError> {
    ///     println!("Request: {}", request.path());
    ///     next.call(request, payload).await
    /// }
    ///
    /// let router = Router::new().middleware(logger);
    /// ```
    pub fn middleware<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse, UnirouteError>> + 'static,
    {
        self.middlewares.push(erase_middleware(handler));
        self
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
        self.on_request = Some(Arc::new(move |request, payload| {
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
        self.on_response = Some(Arc::new(move |response, request| {
            Box::pin(handler(response, request))
        }));

        self
    }

    /// Registers an asynchronous handler for errors encountered during
    /// request processing.
    ///
    /// The error handler receives the error and the request that was being
    /// processed. It must return the HTTP response that should be sent
    /// to the client.
    ///
    /// The handler is invoked when an error is propagated from router
    /// middleware, the on-request hook, endpoint middleware, a route
    /// handler, or the on-response hook.
    ///
    /// If no error handler is registered, errors are returned from
    /// [`Router::handle`] unchanged.
    ///
    /// The error handler returns a response directly rather than a
    /// `Result`. Errors produced while handling an error are therefore
    /// not passed back through the error handler.
    ///
    /// Registering another error handler replaces the previously
    /// configured handler.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{HttpRequest, HttpResponse, Router, UnirouteError};
    /// use http::StatusCode;
    /// use serde_json::json;
    ///
    /// let router = Router::new()
    ///     .on_error(|error, request: HttpRequest| async move {
    ///         let status = match error {
    ///             UnirouteError::Extractor(_) |
    ///             UnirouteError::Deserialization(_) => StatusCode::BAD_REQUEST,
    ///             _ => StatusCode::INTERNAL_SERVER_ERROR,
    ///         };
    ///
    ///         HttpResponse::build(status).json(json!({
    ///             "error": error.to_string(),
    ///             "path": request.path(),
    ///         }))
    ///     });
    /// ```
    pub fn on_error<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(UnirouteError, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HttpResponse<BoxBody>> + 'static,
    {
        self.on_error = Some(Arc::new(move |error, request| {
            Box::pin(handler(error, request))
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
    pub fn endpoints(mut self, endpoints: Vec<Endpoint>) -> Result<Self, RouteError> {
        for endpoint in endpoints {
            self.register_endpoint(endpoint)?;
        }

        Ok(self)
    }

    /// Registers an endpoint's handlers, middleware, and OpenAPI metadata.
    ///
    /// Each configured HTTP method receives its own registered route containing
    /// a clone of the endpoint's handler and middleware chain. This allows
    /// different methods on the same path to be registered independently.
    ///
    /// Endpoint middleware is stored in registration order and is composed
    /// during request dispatch. The last registered middleware executes first.
    ///
    /// OpenAPI metadata is recorded separately for each successfully registered
    /// path and method.
    ///
    /// Registration fails if the endpoint does not specify any HTTP methods,
    /// if a method is already registered for the same path, or if the underlying
    /// path router rejects the route pattern.
    ///
    /// An endpoint without a handler is not registered.
    ///
    /// This method is internal; public registration is performed through
    /// [`endpoint`](Self::endpoint) and [`extend_endpoints`](Self::extend_endpoints).
    fn register_endpoint(&mut self, endpoint: Endpoint) -> Result<(), RouteError> {
        let path = endpoint.path;
        let methods = endpoint.options.methods;
        let open_api = endpoint.open_api;
        let middlewares = endpoint.middlewares;

        if methods.is_empty() {
            return Err(RouteError::NoMethods(path));
        }

        // Validate that the endpoint does not contain duplicate methods.
        let mut seen_methods = std::collections::HashSet::new();

        for method in &methods {
            if !seen_methods.insert(method) {
                return Err(RouteError::DuplicateMethodInEndpoint {
                    path,
                    method: method.clone(),
                });
            }
        }

        let Some(handler) = endpoint.handler else {
            return Ok(());
        };

        // The route table is uniquely owned while routes are registered.
        let routes = Arc::get_mut(&mut self.routes)
            .expect("cannot register routes after sharing the router");

        // Check for duplicate methods before mutating the route table.
        if let Ok(matched) = routes.at(&path) {
            for method in &methods {
                if matched.value.contains_key(method) {
                    return Err(RouteError::DuplicateMethod {
                        path,
                        method: method.clone(),
                    });
                }
            }

            let matched = routes.at_mut(&path).expect("route was just found");

            for method in &methods {
                matched.value.insert(
                    method.clone(),
                    RegisteredRoute {
                        handler: handler.clone_box(),
                        middlewares: middlewares
                            .iter()
                            .map(|middleware| middleware.clone_box())
                            .collect(),
                    },
                );
            }
        } else {
            let route_methods = methods
                .iter()
                .cloned()
                .map(|method| {
                    (
                        method,
                        RegisteredRoute {
                            handler: handler.clone_box(),
                            middlewares: middlewares
                                .iter()
                                .map(|middleware| middleware.clone_box())
                                .collect(),
                        },
                    )
                })
                .collect();

            routes.insert(path.clone(), route_methods)?;
        }

        // Record OpenAPI metadata only after successful registration.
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

/// Dispatches a request after router-level middleware has completed.
///
/// This function owns the route table and hooks required to process the
/// request, allowing it to be used as the terminal continuation of the
/// router middleware pipeline.
///
/// Request processing follows these steps:
///
/// 1. Runs the optional on-request hook.
/// 2. Returns immediately if the hook produces a response.
/// 3. Matches the request path against the registered routes.
/// 4. Returns a `404 Not Found` response if no path matches.
/// 5. Returns a `405 Method Not Allowed` response, including the `Allow`
///    header, if the path matches but the HTTP method is not registered.
/// 6. Populates the request's route parameters.
/// 7. Composes and executes the endpoint middleware chain.
/// 8. Invokes the route handler and, after a successful handler response,
///    runs the optional on-response hook.
///
/// Endpoint middleware executes in registration order. The on-response
/// hook runs before endpoint middleware processes the response on its way
/// back through the chain.
///
/// The returned response is subsequently passed back through router-level
/// middleware.
async fn dispatch(
    routes: Arc<PathRouter<HashMap<Method, RegisteredRoute>>>,
    on_request: Option<OnRequestHandler>,
    on_response: Option<OnResponseHandler>,
    mut request: HttpRequest,
    mut payload: Payload,
) -> Result<HttpResponse<BoxBody>, UnirouteError> {
    // ----- On Request
    if let Some(on_request) = on_request {
        match on_request(request, payload).await? {
            OnRequest::Request {
                request: new_request,
                payload: new_payload,
            } => {
                request = new_request;
                payload = new_payload;
            }

            OnRequest::Response(response) => {
                return Ok(response);
            }
        }
    }

    // ----- Route Matching
    let matched = match routes.at(&*request.path()) {
        Ok(matched) => matched,
        Err(_) => {
            return Ok(HttpResponse::NotFound().finish());
        }
    };

    let Some(route) = matched.value.get(&*request.method()) else {
        let mut methods: Vec<_> = matched.value.keys().cloned().collect();
        methods.sort_unstable();

        let allow = methods
            .iter()
            .map(Method::as_str)
            .collect::<Vec<_>>()
            .join(", ");

        let value =
            HeaderValue::from_str(&allow).map_err(|err| UnirouteError::Internal(Box::new(err)))?;

        return Ok(HttpResponse::MethodNotAllowed()
            .insert_header(ALLOW, value)
            .finish());
    };

    // Populate route parameters before endpoint middleware executes.
    *request.match_info_mut() = matched
        .params
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    // Clone the route components so the endpoint pipeline owns them.
    let (handler, middlewares) = route.clone_parts();

    // ----- Handler
    let terminal: MiddlewareFunction = Box::new(move |request, mut payload| {
        Box::pin(async move {
            let response = handler.call(&request, &mut payload).await?;

            // Preserve the existing on-response hook behavior:
            // it runs only after a successful handler response.
            match on_response {
                Some(on_response) => on_response(response, request).await,
                None => Ok(response),
            }
        })
    });

    // The first registered endpoint middleware executes first.
    let next = compose(middlewares, terminal);

    next(request, payload).await
}
