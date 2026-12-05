use std::{collections::HashMap, future::Future, rc::Rc, sync::Arc};

use http::Method;
use matchit::Router as PathRouter;
use serde_json::{Map, Value};
use utoipa::openapi::{Info, OpenApi, Paths};

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse, Next, RouteError,
    endpoint::OpenApiMetadata,
    error::UnirouteError,
    handler::ErasedHandler,
    middleware::{ErasedMiddleware, erase_middleware},
    openapi::{
        OpenApiConfig, OpenApiError, openapi_method_name, openapi_operation, validate_operation,
    },
    router::WorkerRouter,
    types::{
        AppDataFactory, BoxBody, OnErrorHandler, OnRequest, OnRequestHandler, OnResponseHandler,
        Payload, SharedAppData,
    },
};

// -------------------- Registered routes --------------------

/// Stores the handler and middleware registered for a route and HTTP method.
///
/// Each HTTP method registered for an endpoint receives its own
/// `RegisteredRoute`, containing a clone of the endpoint's handler and
/// middleware chain.
pub(crate) struct RegisteredRoute {
    /// The handler invoked when this route is matched.
    handler: Box<dyn ErasedHandler>,

    /// Middleware applied around this route's handler.
    middlewares: Vec<Box<dyn ErasedMiddleware>>,
}

impl Clone for RegisteredRoute {
    /// Clones the handler and middleware so the route can be copied when
    /// the shared route table is modified through copy-on-write.
    fn clone(&self) -> Self {
        Self {
            handler: self.handler.clone_box(),
            middlewares: self
                .middlewares
                .iter()
                .map(|middleware| middleware.clone_box())
                .collect(),
        }
    }
}

impl RegisteredRoute {
    /// Clones the handler and middleware chain stored in this route.
    ///
    /// The returned values can be moved into a request's execution pipeline
    /// without borrowing the route table. Middleware is cloned in registration
    /// order; composition determines the execution order.
    pub(crate) fn clone_parts(&self) -> (Box<dyn ErasedHandler>, Vec<Box<dyn ErasedMiddleware>>) {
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

/// A cheaply cloneable handle to the router configuration.
///
/// The configuration is stored in an [`Arc`]. Cloning a `Router` only clones
/// that `Arc`; builder methods use copy-on-write so changes to one clone do not
/// affect other clones or workers that already share the previous configuration.
///
/// Router middleware runs before route matching. Endpoint middleware runs
/// after a route has been matched and before its handler.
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
#[derive(Clone)]
pub struct Router {
    /// Shared router configuration. Mutating builder methods obtain
    /// copy-on-write access through `Arc::make_mut`.
    inner: Arc<RouterInner>,
}

/// The complete configuration shared by router handles and worker routers.
///
/// This type is immutable once shared. Builder methods clone it when
/// necessary and modify the resulting uniquely owned copy.
#[derive(Default)]
pub(crate) struct RouterInner {
    /// Registered paths and their method-specific routes.
    ///
    /// The route table has its own `Arc` so workers can share it independently
    /// of the lifetime of the router handle that created them.
    pub(crate) routes: Arc<PathRouter<HashMap<Method, RegisteredRoute>>>,

    /// OpenAPI metadata recorded for successfully registered endpoints.
    pub(crate) openapi_operations: Vec<(String, Method, OpenApiMetadata)>,

    /// Document-level OpenAPI configuration.
    pub(crate) openapi_config: Option<OpenApiConfig>,

    /// Application data shared across workers.
    pub(crate) shared_app_data: Arc<SharedAppData>,

    /// Factories used to populate each worker's local application data.
    pub(crate) app_data_factories: Vec<AppDataFactory>,

    /// Optional hook executed before route matching.
    pub(crate) on_request: Option<OnRequestHandler>,

    /// Optional hook executed after a successful handler response.
    pub(crate) on_response: Option<OnResponseHandler>,

    /// Optional handler for errors propagated by the request pipeline.
    pub(crate) on_error: Option<OnErrorHandler>,

    /// Middleware wrapping the complete request-dispatch pipeline.
    pub(crate) middlewares: Vec<Box<dyn ErasedMiddleware>>,
}

impl Clone for RouterInner {
    /// Clones the configuration while retaining shared ownership of the
    /// route table and shared application data.
    ///
    /// Middleware is cloned through its type-erased clone implementation.
    /// The route table itself is cloned later only if it is mutated.
    fn clone(&self) -> Self {
        Self {
            routes: Arc::clone(&self.routes),
            openapi_operations: self.openapi_operations.clone(),
            openapi_config: self.openapi_config.clone(),
            shared_app_data: Arc::clone(&self.shared_app_data),
            app_data_factories: self.app_data_factories.clone(),
            on_request: self.on_request.clone(),
            on_response: self.on_response.clone(),
            on_error: self.on_error.clone(),
            middlewares: self
                .middlewares
                .iter()
                .map(|middleware| middleware.clone_box())
                .collect(),
        }
    }
}

impl Default for Router {
    fn default() -> Self {
        let mut inner = RouterInner::default();
        inner.openapi_config = Some(OpenApiConfig::default());

        Self {
            inner: Arc::new(inner),
        }
    }
}

impl Router {
    /// Creates an empty router.
    ///
    /// The returned router has no user-registered routes, hooks, or
    /// application data. The built-in Scalar and OpenAPI JSON routes are
    /// enabled by default.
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

    /// Creates a worker-local router instance.
    ///
    /// Each registered application-data factory is invoked once when this
    /// method is called. The resulting values belong to the returned worker
    /// and are shared by requests handled through that worker.
    ///
    /// Call this once during server-worker initialization, not once per request.
    ///
    /// # Example
    ///
    /// ```ignore
    /// use actix_web::{web, App, HttpServer};
    /// use uniroute::{Endpoint, Method, Router};
    ///
    /// let router = Router::new()
    ///     .app_data(String::from("shared"))
    ///     .app_data_factory(|| std::cell::RefCell::new(0))
    ///     .endpoint(
    ///         Endpoint::path("/hello")
    ///             .method(Method::GET)
    ///             .handler(|| async { "Hello".to_string() })
    ///     )?;
    ///
    /// HttpServer::new(move || {
    ///     let worker_router = web::Data::new(router.worker());
    ///
    ///     App::new()
    ///         .app_data(worker_router)
    ///         .default_service(web::to(uniroute::adapters::actix::handler))
    /// })
    /// .bind(("127.0.0.1", 8080))?
    /// .run()
    /// .await
    /// ```
    pub fn worker(&self) -> WorkerRouter {
        let mut app_data = Extensions::new();

        for factory in &self.inner.app_data_factories {
            factory(&mut app_data);
        }

        WorkerRouter {
            inner: Arc::clone(&self.inner),
            app_data: Rc::new(app_data),
        }
    }

    /// Processes an incoming request and returns its response, if handled.
    ///
    /// This convenience method creates a temporary worker instance. For server
    /// integrations, create a [`WorkerRouter`] once per worker using
    /// [`Router::worker`] instead.
    pub async fn handle(
        &self,
        request: HttpRequest,
        payload: Payload,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        self.worker().handle(request, payload).await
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
        Arc::make_mut(&mut self.inner)
            .middlewares
            .push(erase_middleware(handler));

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
        Arc::make_mut(&mut self.inner).on_request = Some(Arc::new(move |request, payload| {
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
        Arc::make_mut(&mut self.inner).on_response = Some(Arc::new(move |response, request| {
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
    ///         let body = json!({
    ///            "error": error.to_string(),
    ///            "path": request.path(),
    ///         });
    ///
    ///         HttpResponse::InternalServerError()
    ///             .json(&body)
    ///             .expect("failed to serialize error response")
    /// });
    /// ```
    pub fn on_error<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(UnirouteError, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HttpResponse<BoxBody>> + 'static,
    {
        Arc::make_mut(&mut self.inner).on_error = Some(Arc::new(move |error, request| {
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
    /// [`Router::endpoint`]. If any registration fails, the method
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
    ///     .endpoints(endpoints)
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
    /// during request dispatch. The first registered middleware executes first.
    ///
    /// OpenAPI metadata is recorded separately for each successfully registered
    /// path and method.
    ///
    /// Registration fails if the endpoint does not specify any HTTP methods,
    /// if a method is already registered for the same path, or if the underlying
    /// path router rejects the route pattern.
    ///
    /// An endpoint without a handler is not registered.
    fn register_endpoint(&mut self, endpoint: Endpoint) -> Result<(), RouteError> {
        Self::register_endpoint_inner(Arc::make_mut(&mut self.inner), endpoint)
    }

    /// Registers an endpoint directly into a uniquely owned router configuration.
    ///
    /// The caller obtains the mutable configuration through `Arc::make_mut`,
    /// which ensures that other router clones and existing workers retain
    /// their previous configuration.
    fn register_endpoint_inner(
        inner: &mut RouterInner,
        endpoint: Endpoint,
    ) -> Result<(), RouteError> {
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

        // Obtain unique mutable access to the route table. If it is shared
        // with another router configuration or worker, Arc::make_mut clones it.
        let routes = Arc::make_mut(&mut inner.routes);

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

        // Record OpenAPI metadata only after successful route registration.
        if let Some(metadata) = open_api {
            for method in methods {
                inner
                    .openapi_operations
                    .push((path.clone(), method, metadata.clone()));
            }
        }

        Ok(())
    }

    // ----- OpenAPI

    /// Generates an OpenAPI document from registered endpoint metadata.
    ///
    /// Only endpoints configured with [`Endpoint::open_api`] are included.
    /// Each registered path and supported HTTP method becomes an operation
    /// in the generated document.
    ///
    /// The supplied title and version populate the document's information.
    /// Additional document-level metadata can be configured through
    /// [`Router::openapi_config`].
    ///
    /// Returns an error if metadata cannot be serialized or if validation
    /// detects duplicate operation IDs, duplicate parameters, duplicate
    /// response statuses, or undocumented path parameters.
    pub fn openapi(
        &self,
        title: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<OpenApi, OpenApiError> {
        generate_openapi(
            &self.inner.openapi_operations,
            self.inner.openapi_config.as_ref(),
            title.into(),
            version.into(),
        )
    }

    /// Configures document-level OpenAPI metadata.
    ///
    /// This configuration applies to the document generated by
    /// [`Router::openapi`]. Operation-specific metadata should be configured
    /// through [`Endpoint::open_api`].
    ///
    /// The configured Scalar and JSON paths are handled before user-registered
    /// routes. Change those paths or disable the built-in routes if they
    /// conflict with application endpoints.
    ///
    /// Calling this method replaces any previously configured OpenAPI
    /// document configuration.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{OpenApiConfig, Router};
    ///
    /// let router = Router::new()
    ///     .openapi_config(OpenApiConfig::default());
    /// ```
    pub fn openapi_config(mut self, config: OpenApiConfig) -> Self {
        Arc::make_mut(&mut self.inner).openapi_config = Some(config);
        self
    }

    // ----- Application data

    /// Registers application data shared across all workers.
    ///
    /// The value is stored behind an `Arc`. Each worker receives a clone of
    /// that `Arc`, so all workers access the same underlying value.
    ///
    /// The value must implement `Send + Sync + 'static`.
    ///
    /// Registering another value of the same type replaces the previously
    /// registered value.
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
        let data = Arc::new(data);
        let inner = Arc::make_mut(&mut self.inner);

        Arc::make_mut(&mut inner.shared_app_data).insert_arc(Arc::clone(&data));

        inner.app_data_factories.push(Arc::new(move |extensions| {
            extensions.insert(Arc::clone(&data));
        }));

        self
    }

    /// Registers a factory that creates application data separately for each
    /// worker.
    ///
    /// The factory must implement `Send + Sync` because it is stored in the
    /// shared router configuration. The value it produces only needs to
    /// implement `'static`; it may be `!Send` and `!Sync`.
    ///
    /// The factory is invoked once for each [`Router::worker`] call.
    ///
    /// Registering another factory that produces the same type replaces the
    /// previously registered value within each worker.
    ///
    /// # Example
    ///
    /// ```
    /// use std::cell::RefCell;
    /// use uniroute::Router;
    ///
    /// let router = Router::new()
    ///     .app_data_factory(|| RefCell::new(0_usize));
    /// ```
    pub fn app_data_factory<T, F>(mut self, factory: F) -> Self
    where
        T: 'static,
        F: Fn() -> T + Send + Sync + 'static,
    {
        Arc::make_mut(&mut self.inner)
            .app_data_factories
            .push(Arc::new(move |extensions| {
                extensions.insert(Rc::new(factory()));
            }));

        self
    }

    /// Returns a reference to shared application data of type `T`.
    ///
    /// This method only accesses values registered through [`Router::app_data`].
    /// Worker-local values registered through [`Router::app_data_factory`]
    /// are created when a worker is initialized and are not available here.
    ///
    /// Returns `None` if no shared value of type `T` has been registered.
    pub fn get_app_data<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.inner.shared_app_data.get::<T>()
    }
}

/// Generates an OpenAPI document from registered operations and document configuration.
pub(crate) fn generate_openapi(
    operations: &[(String, Method, OpenApiMetadata)],
    config: Option<&OpenApiConfig>,
    title: String,
    version: String,
) -> Result<OpenApi, OpenApiError> {
    let mut paths = Map::<String, Value>::new();
    let mut operation_ids = std::collections::HashSet::new();

    for (path, method, metadata) in operations {
        let Some(method_name) = openapi_method_name(method) else {
            continue;
        };

        validate_operation(path, metadata, &mut operation_ids)?;
        let operation = openapi_operation(metadata)?;

        let path_item = paths
            .entry(path.clone())
            .or_insert_with(|| Value::Object(Map::new()));

        if let Some(path_item) = path_item.as_object_mut() {
            path_item.insert(method_name.to_string(), operation);
        }
    }

    let paths = serde_json::from_value::<Paths>(Value::Object(paths))?;
    let mut document = OpenApi::new(Info::new(title, version), paths);

    if let Some(config) = config {
        if let Some(openapi_version) = &config.version {
            document.openapi = openapi_version.clone();
        }

        document.servers = config.servers.clone();
        document.components = config.components.clone();
        document.security = config.security.clone();
        document.tags = config.tags.clone();
        document.external_docs = config.external_docs.clone();
        document.json_schema_dialect = config.json_schema_dialect.clone();
        document.self_uri = config.self_uri.clone();
    }

    Ok(document)
}
