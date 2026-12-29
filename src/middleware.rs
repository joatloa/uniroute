//! Middleware traits, types, and composition for the request-processing pipeline.
//!
//! Middleware wraps request processing to provide functionality such as
//! logging, authentication, request modification, and response modification.
//!
//! Each middleware receives an [`HttpRequest`], its [`Payload`], and a
//! [`Next`] continuation. It can perform work before calling the continuation,
//! inspect or modify the resulting response, or return a response without
//! continuing the pipeline.
//!
//! Middleware is composed in registration order, with each middleware
//! wrapping the middleware registered after it.

use std::{future::Future, pin::Pin, sync::Arc};

use crate::{
    HttpRequest, HttpResponse, ToResponse,
    error::UnirouteError,
    types::{BoxBody, Payload},
    utils::into_boxed_response,
};

// -------------------- Types --------------------

/// The future returned by a middleware function.
///
/// The future resolves to either an HTTP response with a type-erased body
/// or a [`UnirouteError`].
///
/// Middleware futures must be `Send` so they can be used by Uniroute's
/// asynchronous request-processing pipeline.
pub type MiddlewareFuture =
    Pin<Box<dyn Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + Send>>;

/// The function that runs after the last middleware.
pub(crate) type Terminal = Box<dyn FnOnce(HttpRequest, Payload) -> MiddlewareFuture + Send>;

/// Middleware in registration order, shared by every request.
pub(crate) type Middlewares = Arc<[Arc<dyn ErasedMiddleware>]>;

// -------------------- Next --------------------

/// Represents the continuation of the request-processing pipeline.
///
/// Middleware receives a [`Next`] value and can call [`Next::call`] to
/// pass the request and payload to the next middleware or, when no
/// middleware remains, the terminal request handler.
///
/// A middleware does not have to call `Next::call`. It can instead
/// return a response directly, effectively short-circuiting the pipeline.
///
/// `Next` is consumed when called, ensuring that the continuation can
/// only be invoked once.
///
/// # Example
///
/// ```
/// use uniroute::{HttpRequest, Next, ToResponse, types::Payload};
///
/// async fn middleware(
///     request: HttpRequest,
///     payload: Payload,
///     next: Next,
/// ) -> Result<impl ToResponse, uniroute::UnirouteError> {
///     // Perform work before the next middleware or handler.
///     let response = next.call(request, payload).await?;
///
///     // Perform work after the next middleware or handler.
///     Ok(response)
/// }
/// ```
pub struct Next {
    middlewares: Middlewares,
    /// The middleware to run next.
    position: usize,
    terminal: Terminal,
}

impl Next {
    /// Continues processing the request.
    ///
    /// Passes ownership of the request and payload to the next middleware
    /// or terminal request handler and awaits its response.
    ///
    /// This method consumes `self`, so the continuation cannot be called
    /// more than once.
    pub async fn call(
        mut self,
        request: HttpRequest,
        payload: Payload,
    ) -> Result<HttpResponse<BoxBody>, UnirouteError> {
        let future = match self.middlewares.get(self.position).cloned() {
            Some(middleware) => {
                self.position += 1;
                middleware.call(request, payload, self)
            }
            None => (self.terminal)(request, payload),
        };

        future.await
    }

    /// Creates the continuation that runs every middleware, then `terminal`.
    pub(crate) fn new(middlewares: Middlewares, terminal: Terminal) -> Self {
        Self {
            middlewares,
            position: 0,
            terminal,
        }
    }
}

// -------------------- Type Erasure --------------------

/// A type-erased middleware implementation.
///
/// This trait allows middleware functions with different concrete types
/// to be stored and executed through a common interface.
///
/// It is used internally by the middleware composition pipeline.
pub(crate) trait ErasedMiddleware: Send + Sync {
    /// Executes the middleware.
    ///
    /// The middleware receives ownership of the request, payload, and
    /// continuation. It can call the continuation to proceed through
    /// the pipeline or return a response directly.
    fn call(&self, request: HttpRequest, payload: Payload, next: Next) -> MiddlewareFuture;
}

/// Adapts a middleware function to the erased middleware interface.
///
/// The adapter stores the original middleware function and forwards
/// execution through the [`ErasedMiddleware`] interface.
struct MiddlewareAdapter<F> {
    handler: F,
}

impl<F> MiddlewareAdapter<F> {
    /// Creates an adapter around the supplied middleware function.
    fn new(handler: F) -> Self {
        Self { handler }
    }
}

impl<F, Fut, R> ErasedMiddleware for MiddlewareAdapter<F>
where
    F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<R, UnirouteError>> + Send + 'static,
    R: ToResponse,
{
    /// Executes the stored middleware function.
    ///
    /// The middleware's response is converted into the common
    /// [`MiddlewareFuture`] type.
    fn call(&self, request: HttpRequest, payload: Payload, next: Next) -> MiddlewareFuture {
        let future = (self.handler)(request, payload, next);

        Box::pin(async move { Ok(into_boxed_response(future.await?)) })
    }
}

/// Converts a middleware function into its erased representation.
///
/// This allows middleware functions to be stored in a collection and
/// composed without retaining their concrete function types.
///
/// The function must be cloneable, thread-safe, and return a `Send`
/// future producing a [`ToResponse`] value or [`UnirouteError`].
pub(crate) fn erase_middleware<F, Fut, R>(handler: F) -> Arc<dyn ErasedMiddleware>
where
    F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<R, UnirouteError>> + Send + 'static,
    R: ToResponse,
{
    Arc::new(MiddlewareAdapter::new(handler))
}
