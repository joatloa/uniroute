use std::{collections::HashMap, future::Future, sync::Arc};

use http::Method;
use matchit::Router as PathRouter;
use utoipa::openapi::OpenApi;

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse, Next, RouteError, ToResponse,
    endpoint::{OpenApiMetadata, UtoipaPathMetadata},
    error::UnirouteError,
    handler::ErasedHandler,
    middleware::{ErasedMiddleware, erase_middleware},
    openapi::{OpenApiConfig, OpenApiError, generate_openapi},
    router::handle_request,
    types::{BoxBody, OnErrorHandler, OnRequest, OnRequestHandler, OnResponseHandler, Payload},
    utils::into_boxed_response,
};

// -------------------- Registered routes --------------------

/// Stores the handler and middleware registered for a route and HTTP method.
///
/// Each HTTP method registered for an endpoint receives its own
/// `RegisteredRoute`, containing a clone of the endpoint's handler and
/// middleware chain.
pub(crate) struct RegisteredRoute {
    /// The registered route pattern.
    pub(crate) path: String,

    /// The handler invoked when this route is matched.
    handler: Box<dyn ErasedHandler>,

    /// Middleware applied around this route's handler.
    ///
    /// Middleware is stored in registration order and composed when the
    /// request is dispatched.
    middlewares: Vec<Box<dyn ErasedMiddleware>>,
}

impl Clone for RegisteredRoute {
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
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
/// affect other clones.
///
/// Application data is shared across requests using reference counting.
/// Registered application data must implement `Send + Sync + 'static`.
///
/// Router middleware runs before the request-dispatch pipeline, including
/// route matching. Endpoint middleware runs after a route has been matched
/// and before its handler.
///
/// Middleware at each level executes in registration order: the first
/// registered middleware runs first. Responses travel back through the
/// middleware chain in reverse order.
///
/// # Request processing
///
/// 1. Router middleware runs in registration order.
/// 2. The on-request hook runs.
/// 3. Configured built-in OpenAPI endpoints are checked.
/// 4. The router matches the request path and HTTP method.
/// 5. Endpoint middleware runs in registration order.
/// 6. The handler executes.
/// 7. The on-response hook runs after a successful handler response.
/// 8. Responses travel back through endpoint and router middleware.
///
/// Router middleware also receives responses produced by the dispatch
/// pipeline when route matching fails, including `404 Not Found` and
/// `405 Method Not Allowed` responses.
///
/// # Cloning and configuration
///
/// Cloning a router shares its current configuration. Calling a builder
/// method on one clone does not modify the configuration of another clone:
/// the shared configuration is copied when mutable access is required.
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
    pub(crate) inner: Arc<RouterInner>,
}

/// The complete configuration shared by router handles.
///
/// Builder methods clone the configuration when necessary and modify
/// the resulting uniquely owned copy.
#[derive(Default)]
pub(crate) struct RouterInner {
    /// Registered paths and their method-specific routes.
    pub(crate) routes: Arc<PathRouter<HashMap<Method, RegisteredRoute>>>,

    /// OpenAPI metadata recorded for successfully registered endpoints.
    ///
    /// Each entry contains an endpoint path, its HTTP method, and the
    /// associated manually configured operation metadata.
    pub(crate) openapi_operations: Vec<(String, Method, OpenApiMetadata)>,

    /// Document-level OpenAPI configuration.
    pub(crate) openapi_config: Option<OpenApiConfig>,

    /// Operations generated by Utoipa path macros.
    pub(crate) utoipa_paths: Vec<UtoipaPathMetadata>,

    /// An optional complete OpenAPI document imported from Utoipa.
    pub(crate) openapi_document: Option<Arc<OpenApi>>,

    /// Application data shared across requests.
    ///
    /// The extensions container stores values using shared ownership.
    pub(crate) app_data: Arc<Extensions>,

    /// Optional hook executed before OpenAPI endpoint resolution and route matching.
    pub(crate) on_request: Option<OnRequestHandler>,

    /// Optional hook executed after a successful endpoint handler response.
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
            utoipa_paths: self.utoipa_paths.clone(),
            openapi_document: self.openapi_document.clone(),
            app_data: Arc::clone(&self.app_data),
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
    /// Creates a router with the default configuration.
    ///
    /// Built-in Scalar and OpenAPI JSON endpoints are enabled by default.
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
    /// The returned router has no user-registered routes, middleware, hooks,
    /// or application data. The built-in Scalar and OpenAPI JSON endpoints
    /// are enabled by default.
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
    /// The request and payload are passed through router-level middleware,
    /// hooks, route matching, endpoint middleware, and the selected handler.
    ///
    /// If an error handler is configured, errors propagated by the request
    /// pipeline are converted into responses. Otherwise, those errors are
    /// returned to the caller.
    ///
    /// Every current dispatch outcome produces a response, including unmatched
    /// paths (`404`) and unsupported methods (`405`), so this implementation
    /// currently returns `Some` for every successful dispatch. The `Option`
    /// remains part of the public return type; callers should still handle
    /// `None` when matching the result.
    ///
    /// # Errors
    ///
    /// Returns an [`UnirouteError`] when request processing fails and no
    /// error handler is configured to convert the error into a response.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use uniroute::{HttpRequest, Payload, Router};
    ///
    /// async fn process(
    ///     router: &Router,
    ///     request: HttpRequest,
    ///     payload: Payload,
    /// ) {
    ///     let response = router.handle(request, payload).await;
    /// }
    /// ```
    pub async fn handle(
        &self,
        request: HttpRequest,
        payload: Payload,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        handle_request(&self.inner, request, payload).await
    }

    // ----- Middleware

    /// Registers middleware that runs before the request-dispatch pipeline.
    ///
    /// Router middleware wraps the complete dispatch process. It therefore
    /// runs before the on-request hook, OpenAPI endpoint resolution, route
    /// matching, endpoint middleware, and the route handler.
    ///
    /// Middleware can inspect the request, access or modify request
    /// extensions, short-circuit processing by returning a response, or pass
    /// the request to the next stage using [`Next::call`].
    ///
    /// The request's HTTP metadata is immutable. Middleware cannot rewrite
    /// the request method or URI through [`HttpRequest`].
    ///
    /// Router middleware executes in registration order. The first registered
    /// middleware runs first and wraps the subsequent middleware and dispatch
    /// pipeline. Responses travel back through the middleware chain in reverse
    /// order.
    ///
    /// Middleware handlers must be `Clone + Send + Sync + 'static`, and their
    /// returned futures must be `Send + 'static`.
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
    ///
    ///     let response = next.call(request, payload).await?;
    ///
    ///     println!("Response status: {}", response.status());
    ///     Ok(response)
    /// }
    ///
    /// let router = Router::new().middleware(logger);
    /// ```
    pub fn middleware<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse, UnirouteError>> + Send + 'static,
    {
        Arc::make_mut(&mut self.inner)
            .middlewares
            .push(erase_middleware(handler));

        self
    }

    // ----- Hooks

    /// Registers an asynchronous hook that runs before OpenAPI endpoint
    /// resolution and route matching.
    ///
    /// The hook receives the incoming request and payload and must return
    /// an [`OnRequest`] outcome.
    ///
    /// It can:
    ///
    /// - Return `OnRequest::Request` with a request and payload to continue
    ///   normal processing.
    /// - Return `OnRequest::Response` with any type implementing
    ///   [`ToResponse`] to immediately produce a response without resolving
    ///   an OpenAPI endpoint, matching a user route, or invoking a route
    ///   handler.
    ///
    /// Router-level middleware runs before this hook. A response returned by
    /// the hook travels back through router-level middleware.
    ///
    /// Registering another on-request hook replaces the previously
    /// configured hook.
    ///
    /// The handler and its returned future must be `Send`; the handler must
    /// also be `Sync`.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{OnRequest, ToResponse, Router};
    ///
    /// let router = Router::new().on_request(|request, payload| async move {
    ///     if request.path() == "/blocked" {
    ///         OnRequest::response("Forbidden")
    ///     } else {
    ///         OnRequest::Request { request, payload }
    ///     }
    /// });
    /// ```
    pub fn on_request<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpRequest, Payload) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = OnRequest> + Send + 'static,
    {
        Arc::make_mut(&mut self.inner).on_request = Some(Arc::new(move |request, payload| {
            let future = handler(request, payload);

            Box::pin(async move {
                match future.await {
                    OnRequest::Request { request, payload } => {
                        OnRequest::Request { request, payload }
                    }
                    OnRequest::Response(response) => {
                        OnRequest::Response(into_boxed_response(response))
                    }
                }
            })
        }));

        self
    }

    /// Registers an asynchronous hook that runs after a route handler
    /// successfully produces a response.
    ///
    /// The hook receives the response and the request that produced it,
    /// and must return the response that should continue through the
    /// response pipeline. The returned value can be any type implementing
    /// [`ToResponse`].
    ///
    /// The hook runs before the response travels back through endpoint
    /// middleware and router-level middleware.
    ///
    /// It is not called when:
    ///
    /// - No route matches the request path.
    /// - The path matches but the HTTP method is not registered.
    /// - An on-request hook returns an early response.
    /// - The request targets a built-in OpenAPI endpoint.
    /// - An earlier stage, such as middleware or argument extraction,
    ///   propagates a pipeline error.
    ///
    /// Registering another on-response hook replaces the previously
    /// configured hook.
    ///
    /// The handler and its returned future must be `Send`; the handler must
    /// also be `Sync`.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new().on_response(|_response, _request| async {
    ///     "Response replaced by the hook"
    /// });
    /// ```
    pub fn on_response<F, Fut, R>(mut self, handler: F) -> Self
    where
        F: Fn(HttpResponse<BoxBody>, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = R> + Send + 'static,
        R: ToResponse,
    {
        Arc::make_mut(&mut self.inner).on_response = Some(Arc::new(move |response, request| {
            let future = handler(response, request);

            Box::pin(async move { into_boxed_response(future.await) })
        }));

        self
    }

    /// Registers an asynchronous handler for errors encountered during
    /// request processing.
    ///
    /// The error handler receives the error and the request that was being
    /// processed. It must return the response that should be sent to
    /// the client. The returned value can be any type implementing
    /// [`ToResponse`].
    ///
    /// The handler is invoked when an error is propagated from router
    /// middleware, endpoint middleware, an extractor, or OpenAPI document
    /// generation during a request. The `on_request` and `on_response` hooks
    /// return outcomes directly rather than `Result` values, and a handler's
    /// `Result` return is converted through [`ToResponse`]; neither is itself
    /// sent to this error handler as a pipeline error.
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
    /// The handler and its returned future must be `Send`; the handler must
    /// also be `Sync`.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{HttpRequest, HttpResponse, Router};
    /// use serde_json::json;
    ///
    /// let router = Router::new()
    ///     .on_error(|error, request: HttpRequest| async move {
    ///         let body = json!({
    ///             "error": error.to_string(),
    ///             "path": request.path(),
    ///         });
    ///
    ///         HttpResponse::InternalServerError().json(&body)
    ///     });
    /// ```
    pub fn on_error<F, Fut, R>(mut self, handler: F) -> Self
    where
        F: Fn(UnirouteError, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = R> + Send + 'static,
        R: ToResponse,
    {
        Arc::make_mut(&mut self.inner).on_error = Some(Arc::new(move |error, request| {
            let future = handler(error, request);

            Box::pin(async move { into_boxed_response(future.await) })
        }));

        self
    }

    // ----- Endpoint registration

    /// Registers an endpoint with the router.
    ///
    /// The endpoint must specify at least one HTTP method. Registering a
    /// method that already exists for the same path returns
    /// [`RouteError::DuplicateMethod`].
    ///
    /// Different HTTP methods can be registered for the same path.
    ///
    /// An endpoint without a handler is not registered. Such an endpoint
    /// does not add a route or OpenAPI operation.
    ///
    /// # Errors
    ///
    /// Returns a [`RouteError`] if the endpoint has no methods, contains
    /// duplicate methods, conflicts with an existing registration, has
    /// inconsistent Utoipa metadata, or contains a path pattern rejected
    /// by the underlying path router.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Method, Router};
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
    /// [`Router::endpoint`]. Registration stops and returns the first error
    /// encountered.
    ///
    /// # Errors
    ///
    /// Returns the first [`RouteError`] encountered while registering the
    /// supplied endpoints.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Method, Router};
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

    /// Registers an endpoint's handler, middleware, and OpenAPI metadata.
    ///
    /// Each configured HTTP method receives its own registered route
    /// containing a clone of the endpoint's handler and middleware chain.
    /// This allows different methods on the same path to be registered
    /// independently.
    ///
    /// Endpoint middleware is stored in registration order and composed
    /// during request dispatch. The first registered middleware executes first.
    ///
    /// OpenAPI metadata is recorded separately for each successfully
    /// registered path and method.
    ///
    /// An endpoint without a handler is not registered.
    ///
    /// # Errors
    ///
    /// Returns a [`RouteError`] if registration validation fails or the
    /// underlying path router rejects the path pattern.
    fn register_endpoint(&mut self, endpoint: Endpoint) -> Result<(), RouteError> {
        Self::register_endpoint_inner(Arc::make_mut(&mut self.inner), endpoint)
    }

    /// Registers an endpoint directly into a uniquely owned router configuration.
    ///
    /// The caller obtains the mutable configuration through `Arc::make_mut`,
    /// which ensures that other router clones retain their previous
    /// configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`RouteError`] if the endpoint fails validation or cannot
    /// be inserted into the route table.
    fn register_endpoint_inner(
        inner: &mut RouterInner,
        endpoint: Endpoint,
    ) -> Result<(), RouteError> {
        let path = endpoint.path;
        let methods = endpoint.options.methods;
        let open_api = endpoint.open_api;
        let utoipa_path = endpoint.utoipa_path;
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

        // Validate Utoipa Metadata
        if let Some(metadata) = &utoipa_path {
            if metadata.path != path {
                return Err(RouteError::UtoipaPathMismatch {
                    endpoint_path: path,
                    documented_path: metadata.path.clone(),
                });
            }

            let methods_match = methods.len() == metadata.methods.len()
                && methods
                    .iter()
                    .all(|method| metadata.methods.contains(method));

            if !methods_match {
                return Err(RouteError::UtoipaMethodMismatch { path });
            }
        }

        // Obtain unique mutable access to the route table. If it is shared
        // with another router configuration, Arc::make_mut clones it.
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
                        path: path.clone(),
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
                            path: path.clone(),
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

        // Record Utoipa Metadata
        if let Some(metadata) = utoipa_path {
            inner.utoipa_paths.push(metadata);
        }

        Ok(())
    }

    // ----- OpenAPI

    /// Generates an OpenAPI document from the router's registered metadata.
    ///
    /// The generated document combines:
    ///
    /// - Manually configured endpoint metadata.
    /// - Operations generated by Utoipa path macros.
    /// - An optionally imported Utoipa OpenAPI document.
    /// - Document-level OpenAPI configuration.
    ///
    /// The supplied title and version are used when no complete OpenAPI
    /// document has been imported.
    ///
    /// This method generates and returns the document; it does not serve
    /// the document over HTTP. The built-in JSON and Scalar endpoints,
    /// when enabled, expose the generated document through the router.
    ///
    /// # Errors
    ///
    /// Returns an [`OpenApiError`] if metadata cannot be serialized or
    /// validation detects conflicting operations, component definitions,
    /// duplicate operation IDs, duplicate parameters, duplicate response
    /// statuses, or undocumented path parameters.
    pub fn openapi(
        &self,
        title: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<OpenApi, OpenApiError> {
        generate_openapi(
            &self.inner.openapi_operations,
            &self.inner.utoipa_paths,
            self.inner.openapi_document.as_deref(),
            self.inner.openapi_config.as_ref(),
            title.into(),
            version.into(),
        )
    }

    /// Configures document-level OpenAPI metadata.
    ///
    /// This configuration supplies document-level settings for
    /// [`Router::openapi`] and controls the built-in JSON and Scalar routes.
    /// The built-in routes use this configuration's `title` and
    /// `document_version`; direct calls to [`Router::openapi`] use the title
    /// and version passed to that method when initializing a new document.
    /// Operation-specific metadata should be configured through
    /// [`Endpoint::open_api`].
    ///
    /// The configured Scalar reference and JSON paths are handled before
    /// user-registered routes. Change those paths or disable the built-in
    /// endpoints if they conflict with application endpoints.
    ///
    /// Calling this method replaces any previously configured OpenAPI
    /// configuration.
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

    /// Imports a complete OpenAPI document generated by Utoipa.
    ///
    /// The imported document provides the initial paths, schemas, components,
    /// security definitions, tags, and document metadata.
    ///
    /// Operations registered through Uniroute are merged into the imported
    /// document. Conflicting path/method combinations or component definitions
    /// return an [`OpenApiError`] when [`Router::openapi`] is called.
    ///
    /// Calling this method replaces any previously imported document.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Router};
    /// use utoipa::{OpenApi};
    ///
    /// #[derive(OpenApi)]
    /// #[openapi()]
    /// struct ApiDoc;
    ///
    /// let router = Router::new()
    ///     .openapi_document(ApiDoc::openapi());
    /// ```
    pub fn openapi_document(mut self, document: OpenApi) -> Self {
        Arc::make_mut(&mut self.inner).openapi_document = Some(Arc::new(document));
        self
    }

    // ----- Application data

    /// Registers application data.
    ///
    /// Application data is stored in the router's extensions container and
    /// shared across requests through reference counting. It can be accessed
    /// by request extractors that support application data.
    ///
    /// The value must implement `Send + Sync + 'static` so it can be shared
    /// safely across threads.
    ///
    /// Registering another value of the same type replaces the previously
    /// registered value.
    ///
    /// Calling this method on a cloned router uses copy-on-write for the
    /// router configuration and its application-data container. Changes
    /// do not modify other router clones.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new()
    ///     .app_data(String::from("application state"));
    /// ```
    pub fn app_data<T: Send + Sync + 'static>(mut self, data: T) -> Self {
        Arc::make_mut(&mut Arc::make_mut(&mut self.inner).app_data).insert(data);

        self
    }

    /// Retrieves registered application data by type.
    ///
    /// Returns a reference to the value registered with [`Router::app_data`],
    /// or `None` if no value of the requested type has been registered.
    ///
    /// The returned reference is tied to the router's borrow and does not
    /// clone the stored value.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new()
    ///     .app_data(String::from("application state"));
    ///
    /// let state = router.get_app_data::<String>().unwrap();
    /// assert_eq!(state, "application state");
    /// ```
    pub fn get_app_data<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.inner.app_data.get::<T>()
    }
}
