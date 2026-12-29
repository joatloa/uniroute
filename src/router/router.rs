use std::{collections::HashSet, future::Future, sync::Arc};

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse, Next, RouteError, ToResponse,
    error::UnirouteError,
    middleware::{Middlewares, erase_middleware},
    openapi::OpenApiState,
    router::{
        handle_request,
        table::{RegisteredRoute, RouteTable},
    },
    types::{BoxBody, OnErrorHandler, OnRequest, OnRequestHandler, OnResponseHandler, Payload},
    utils::into_boxed_response,
};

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
#[derive(Clone, Default)]
pub(crate) struct RouterInner {
    /// Registered paths and their method-specific routes.
    pub(crate) routes: Arc<RouteTable>,

    /// The documentation of the registered endpoints.
    pub(crate) openapi: OpenApiState,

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
    pub(crate) middlewares: Middlewares,

    /// The body limit of endpoints that do not set their own.
    pub(crate) body_limit: Option<usize>,
}

impl Default for Router {
    /// Creates a router with the default configuration.
    ///
    /// Built-in Scalar and OpenAPI JSON endpoints are enabled by default.
    fn default() -> Self {
        Self {
            inner: Arc::new(RouterInner::default()),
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
        self.add_middleware(handler);
        self
    }

    /// Like [`middleware`](Self::middleware), on a borrowed router.
    pub fn add_middleware<F, Fut>(&mut self, handler: F) -> &mut Self
    where
        F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse, UnirouteError>> + Send + 'static,
    {
        let inner = self.inner_mut();
        inner.middlewares = inner
            .middlewares
            .iter()
            .cloned()
            .chain([erase_middleware(handler)])
            .collect();

        self
    }

    // ----- Body limit

    /// Sets how many bytes of a request body can be read, for the endpoints that
    /// do not set [their own limit](Endpoint::body_limit). The default is 2 MiB.
    ///
    /// The limit is enforced while the body is read, so a handler that ignores
    /// the body is not affected. Reading more fails with an error that wraps
    /// [`PayloadTooLarge`](crate::PayloadTooLarge), which becomes a
    /// `413 Payload Too Large` response unless [`on_error`](Self::on_error)
    /// handles it.
    ///
    /// Use `usize::MAX` for no limit. Rocket's own `limits.bytes` applies too,
    /// whichever is lower.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Router;
    ///
    /// let router = Router::new().body_limit(64 * 1024);
    /// ```
    pub fn body_limit(mut self, bytes: usize) -> Self {
        self.inner_mut().body_limit = Some(bytes);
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
        self.inner_mut().on_request = Some(Arc::new(move |request, payload| {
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
        self.inner_mut().on_response = Some(Arc::new(move |response, request| {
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
        self.inner_mut().on_error = Some(Arc::new(move |error, request| {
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
    /// Only identical patterns share their methods. If `/users/{id}` and
    /// `/users/me` are both registered, `/users/me` is always handled by the
    /// endpoints of the static pattern, even if they lack the request's method.
    ///
    /// # Errors
    ///
    /// Returns a [`RouteError`] if the endpoint has no methods or no handler, contains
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
        self.add_endpoint(endpoint)?;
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
        self.add_endpoints(endpoints)?;
        Ok(self)
    }

    /// Like [`endpoints`](Self::endpoints), on a borrowed router.
    ///
    /// # Errors
    ///
    /// Returns the first [`RouteError`]. The endpoints before it stay
    /// registered.
    pub fn add_endpoints(
        &mut self,
        endpoints: impl IntoIterator<Item = Endpoint>,
    ) -> Result<&mut Self, RouteError> {
        for endpoint in endpoints {
            self.add_endpoint(endpoint)?;
        }

        Ok(self)
    }

    /// Like [`endpoint`](Self::endpoint), on a borrowed router.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`endpoint`](Self::endpoint). The router is
    /// then unchanged.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Method, RouteError, Router};
    ///
    /// fn register(router: &mut Router) -> Result<(), RouteError> {
    ///     router.add_endpoint(
    ///         Endpoint::path("/health")
    ///             .method(Method::GET)
    ///             .handler(|| async { "OK" }),
    ///     )?;
    ///     Ok(())
    /// }
    /// ```
    pub fn add_endpoint(&mut self, endpoint: Endpoint) -> Result<&mut Self, RouteError> {
        let path = endpoint.path;
        let methods = endpoint.options.methods;

        // ----- Validate endpoint
        // A missing handler shares the variant, so that `RouteError` gains none.
        let (false, Some(handler)) = (methods.is_empty(), endpoint.handler) else {
            return Err(RouteError::NoMethods(path));
        };

        let mut seen_methods = HashSet::new();

        for method in &methods {
            if !seen_methods.insert(method) {
                return Err(RouteError::DuplicateMethodInEndpoint {
                    path,
                    method: method.clone(),
                });
            }
        }

        endpoint.openapi.validate(&path, &methods)?;

        // ----- Register route
        let route = RegisteredRoute {
            path: path.as_str().into(),
            handler,
            middlewares: endpoint.middlewares.into(),
            body_limit: endpoint.body_limit,
        };
        let inner = self.inner_mut();
        Arc::make_mut(&mut inner.routes).insert(&methods, &route)?;

        // ----- Register documentation
        inner.openapi.register(&path, &methods, endpoint.openapi);

        Ok(self)
    }

    // ----- Composition

    /// Adds the endpoints of another router.
    ///
    /// These come with the endpoints:
    ///
    /// - The other router's middleware and body limit. They only apply to its
    ///   own endpoints, and its middleware runs after this router's.
    /// - Its application data, except for types that this router already has.
    /// - The OpenAPI metadata of the endpoints.
    ///
    /// Everything else belongs to the outer router: the other router's hooks,
    /// OpenAPI configuration and imported document are dropped.
    ///
    /// # Errors
    ///
    /// Returns a [`RouteError`] if a route conflicts with an existing one.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Method, Router};
    ///
    /// let health = Router::new().endpoint(
    ///     Endpoint::path("/health").method(Method::GET).handler(|| async { "OK" }),
    /// )?;
    /// let router = Router::new().merge(health)?;
    /// # Ok::<(), uniroute::RouteError>(())
    /// ```
    pub fn merge(self, other: Router) -> Result<Self, RouteError> {
        self.nest("", other)
    }

    /// Adds the endpoints of another router below a path prefix.
    ///
    /// A trailing slash of the prefix is ignored, and the other router's `/`
    /// becomes the prefix itself. See [`merge`](Self::merge) for what else is
    /// taken from the other router.
    ///
    /// # Errors
    ///
    /// Returns a [`RouteError`] if a route conflicts with an existing one.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::{Endpoint, Method, Router};
    ///
    /// let users = Router::new().endpoint(
    ///     Endpoint::path("/{id}").method(Method::GET).handler(|| async { "user" }),
    /// )?;
    ///
    /// // Serves `/api/users/{id}`.
    /// let router = Router::new().nest("/api/users", users)?;
    /// # Ok::<(), uniroute::RouteError>(())
    /// ```
    pub fn nest(mut self, prefix: &str, other: Router) -> Result<Self, RouteError> {
        let prefix = prefix.trim_end_matches('/');
        let nested = |path: &str| match path {
            "/" if !prefix.is_empty() => prefix.to_owned(),
            path => format!("{prefix}{path}"),
        };
        let other = &other.inner;
        let inner = self.inner_mut();

        // ----- Routes
        let routes = Arc::make_mut(&mut inner.routes);
        for (method, route) in other.routes.iter() {
            let route = RegisteredRoute {
                path: nested(&route.path).into(),
                handler: Arc::clone(&route.handler),
                middlewares: other
                    .middlewares
                    .iter()
                    .chain(route.middlewares.iter())
                    .cloned()
                    .collect(),
                body_limit: route.body_limit.or(other.body_limit),
            };
            routes.insert(std::slice::from_ref(method), &route)?;
        }

        // ----- Documentation
        inner.openapi.nest(&other.openapi, nested);

        // ----- Application data
        let mut app_data = Extensions::clone(&other.app_data);
        app_data.extend(Extensions::clone(&inner.app_data));
        inner.app_data = Arc::new(app_data);

        Ok(self)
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
        self.add_app_data(data);
        self
    }

    /// Like [`app_data`](Self::app_data), on a borrowed router.
    pub fn add_app_data<T: Send + Sync + 'static>(&mut self, data: T) -> &mut Self {
        Arc::make_mut(&mut self.inner_mut().app_data).insert(data);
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

    // ----- Copy-on-write

    /// The configuration, copied first if another clone shares it.
    pub(crate) fn inner_mut(&mut self) -> &mut RouterInner {
        Arc::make_mut(&mut self.inner)
    }
}
