use std::{future::Future, pin::Pin};

use crate::{
    HttpRequest, HttpResponse,
    error::UnirouteError,
    types::{BoxBody, Payload},
};

/// The future returned by a middleware function.
pub type MiddlewareFuture =
    Pin<Box<dyn Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>>>>;

/// A middleware function signature
pub(crate) type MiddlewareFunction = Box<dyn FnOnce(HttpRequest, Payload) -> MiddlewareFuture>;

/// The continuation of the request-processing pipeline.
///
/// Middleware receives a `Next` value and can either:
///
/// - Call [`Next::call`] to continue processing.
/// - Return its own response without calling the continuation.
///
/// `Next` is consumed when called, ensuring that the continuation can
/// only be invoked once.
///
/// # Example
///
/// ```
/// use uniroute::{
///     HttpRequest, HttpResponse, Next, Payload, UnirouteError,
/// };
///
/// async fn logger(
///     request: HttpRequest,
///     payload: Payload,
///     next: Next,
/// ) -> Result<HttpResponse, UnirouteError> {
///     println!("Incoming request: {}", request.path());
///
///     let response = next.call(request, payload).await?;
///
///     println!("Response status: {}", response.status());
///
///     Ok(response)
/// }
/// ```
pub struct Next {
    next: Option<MiddlewareFunction>,
}

impl Next {
    /// Continues processing the request.
    ///
    /// The request and payload are transferred to the next processing
    /// stage. The returned response travels back through the middleware
    /// stack.
    pub async fn call(
        mut self,
        request: HttpRequest,
        payload: Payload,
    ) -> Result<HttpResponse<BoxBody>, UnirouteError> {
        let next = self
            .next
            .take()
            .expect("middleware continuation was already consumed");

        next(request, payload).await
    }

    pub(crate) fn new(next: MiddlewareFunction) -> Self {
        Self { next: Some(next) }
    }
}

/// A type-erased middleware implementation.
pub(crate) trait ErasedMiddleware: Send + Sync {
    /// Executes the middleware.
    fn call(
        self: Box<Self>,
        request: HttpRequest,
        payload: Payload,
        next: Next,
    ) -> MiddlewareFuture;

    /// Creates a boxed clone of the middleware.
    fn clone_box(&self) -> Box<dyn ErasedMiddleware>;
}

/// Adapts a middleware function to the erased middleware interface.
struct MiddlewareAdapter<F> {
    handler: F,
}

impl<F> MiddlewareAdapter<F> {
    fn new(handler: F) -> Self {
        Self { handler }
    }
}

impl<F, Fut> ErasedMiddleware for MiddlewareAdapter<F>
where
    F: FnOnce(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + 'static,
{
    fn call(
        self: Box<Self>,
        request: HttpRequest,
        payload: Payload,
        next: Next,
    ) -> MiddlewareFuture {
        Box::pin(async move { (self.handler)(request, payload, next).await })
    }

    fn clone_box(&self) -> Box<dyn ErasedMiddleware> {
        Box::new(Self {
            handler: self.handler.clone(),
        })
    }
}

/// Converts a middleware function into its erased representation.
pub(crate) fn erase_middleware<F, Fut>(handler: F) -> Box<dyn ErasedMiddleware>
where
    F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + 'static,
{
    Box::new(MiddlewareAdapter::new(handler))
}

/// Composes middleware around a terminal request-processing function.
///
/// Middleware is stored in registration order. Each middleware wraps the
/// subsequent continuation, so middleware executes in registration order
/// and responses travel back through the chain in reverse order.
pub(crate) fn compose(
    middlewares: Vec<Box<dyn ErasedMiddleware>>,
    mut next: MiddlewareFunction,
) -> MiddlewareFunction {
    for middleware in middlewares.into_iter().rev() {
        let continuation = next;

        next = Box::new(move |request, payload| {
            middleware.call(request, payload, Next::new(continuation))
        });
    }

    next
}
