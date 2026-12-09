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

use std::{future::Future, pin::Pin};

use crate::{
    HttpRequest, HttpResponse, ToResponse,
    error::UnirouteError,
    types::{BoxBody, Payload},
    utils::into_boxed_response,
};

/// The future returned by a middleware function.
///
/// The future resolves to either an HTTP response with a type-erased body
/// or a [`UnirouteError`].
///
/// Middleware futures must be `Send` so they can be used by Uniroute's
/// asynchronous request-processing pipeline.
pub type MiddlewareFuture =
    Pin<Box<dyn Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + Send>>;

/// The internal function type used to represent the next middleware
/// or terminal request handler.
///
/// The function takes ownership of the request and payload and returns
/// a future resolving to an HTTP response.
pub(crate) type MiddlewareFunction =
    Box<dyn FnOnce(HttpRequest, Payload) -> MiddlewareFuture + Send>;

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
    next: Option<MiddlewareFunction>,
}

impl Next {
    /// Continues processing the request.
    ///
    /// Passes ownership of the request and payload to the next middleware
    /// or terminal request handler and awaits its response.
    ///
    /// This method consumes `self`, so the continuation cannot be called
    /// more than once.
    ///
    /// # Panics
    ///
    /// Panics if the continuation has already been consumed. Under normal
    /// use, this cannot occur because `Next` itself is consumed by this
    /// method.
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

    /// Creates a continuation for the supplied middleware function.
    ///
    /// This constructor is used internally when composing the middleware
    /// pipeline.
    pub(crate) fn new(next: MiddlewareFunction) -> Self {
        Self { next: Some(next) }
    }
}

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
    fn call(
        self: Box<Self>,
        request: HttpRequest,
        payload: Payload,
        next: Next,
    ) -> MiddlewareFuture;

    /// Creates a boxed clone of the middleware.
    ///
    /// This allows middleware implementations to be cloned without
    /// knowing their concrete types.
    fn clone_box(&self) -> Box<dyn ErasedMiddleware>;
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
    F: FnOnce(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<R, UnirouteError>> + Send + 'static,
    R: ToResponse,
{
    /// Executes the stored middleware function.
    ///
    /// The middleware's response is converted into the common
    /// [`MiddlewareFuture`] type.
    fn call(
        self: Box<Self>,
        request: HttpRequest,
        payload: Payload,
        next: Next,
    ) -> MiddlewareFuture {
        Box::pin(async move {
            let response = (self.handler)(request, payload, next).await?;
            Ok(into_boxed_response(response))
        })
    }

    /// Creates a boxed clone of this middleware adapter.
    fn clone_box(&self) -> Box<dyn ErasedMiddleware> {
        Box::new(Self {
            handler: self.handler.clone(),
        })
    }
}

/// Converts a middleware function into its erased representation.
///
/// This allows middleware functions to be stored in a collection and
/// composed without retaining their concrete function types.
///
/// The function must be cloneable, thread-safe, and return a `Send`
/// future producing a [`ToResponse`] value or [`UnirouteError`].
pub(crate) fn erase_middleware<F, Fut, R>(handler: F) -> Box<dyn ErasedMiddleware>
where
    F: Fn(HttpRequest, Payload, Next) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<R, UnirouteError>> + Send + 'static,
    R: ToResponse,
{
    Box::new(MiddlewareAdapter::new(handler))
}

/// Composes middleware around a terminal request-processing function.
///
/// Middleware is consumed in reverse order so that the first middleware
/// in the input vector becomes the outermost middleware in the resulting
/// pipeline.
///
/// Each middleware receives a [`Next`] continuation that invokes the
/// middleware following it. The final continuation is the supplied
/// request-processing function.
///
/// If a middleware does not invoke its continuation, subsequent
/// middleware and the terminal function are not executed.
///
/// # Arguments
///
/// * `middlewares` - Middleware implementations in registration order.
/// * `next` - The terminal request-processing function.
///
/// # Returns
///
/// A function representing the complete middleware pipeline.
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
