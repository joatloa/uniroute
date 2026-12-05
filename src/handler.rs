use std::{future::Future, pin::Pin};

use bytes::Bytes;
use http::Method;

use crate::{
    HttpResponse, ToResponse,
    error::UnirouteError,
    extract::Extract,
    request::HttpRequest,
    types::{BoxBody, Payload},
};

/// A boxed future returned by an erased handler.
///
/// The future resolves to either an HTTP response with a type-erased body
/// or a [`UnirouteError`].
pub(crate) type HandlerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + 'a>>;

/// Defines how a handler receives its arguments and produces an output.
///
/// A handler is any cloneable function that accepts a tuple of arguments
/// and returns a future. The arguments are typically request extractors
/// implementing [`Extract`].
///
/// Uniroute implements this trait for asynchronous functions with
/// zero to twelve arguments.
///
/// This trait is primarily used internally to adapt handler functions
/// into the request-processing pipeline.
///
/// # Example
///
/// ```
/// use uniroute::Handler;
///
/// async fn greet(name: String) -> String {
///     format!("Hello, {name}!")
/// }
///
/// // The function implements Handler<(String,)>.
/// ```
pub trait Handler<Args>: Clone + 'static {
    /// The value produced when the handler's future completes.
    type Output;

    /// The future returned by the handler.
    type Future: Future<Output = Self::Output>;

    /// Calls the handler with the supplied arguments.
    fn call(&self, args: Args) -> Self::Future;
}

// Implements Handler for functions accepting tuples of arguments.
// Supports zero through twelve arguments.
macro_rules! factory_tuple {
    ($($param:ident)*) => {
        impl<Func, Fut, $($param,)*> Handler<($($param,)*)> for Func
        where
            Func: Fn($($param),*) -> Fut + Clone + 'static,
            Fut: Future,
        {
            type Output = Fut::Output;
            type Future = Fut;

            #[inline]
            #[allow(non_snake_case)]
            fn call(&self, ($($param,)*): ($($param,)*)) -> Self::Future {
                (self)($($param),*)
            }
        }
    };
}

factory_tuple! {}
factory_tuple! { A }
factory_tuple! { A B }
factory_tuple! { A B C }
factory_tuple! { A B C D }
factory_tuple! { A B C D E }
factory_tuple! { A B C D E F }
factory_tuple! { A B C D E F G }
factory_tuple! { A B C D E F G H }
factory_tuple! { A B C D E F G H I }
factory_tuple! { A B C D E F G H I J }
factory_tuple! { A B C D E F G H I J K }
factory_tuple! { A B C D E F G H I J K L }

// ---------------- Erased Handler ----------------

/// An object-safe representation of a request handler.
///
/// This trait allows handlers with different concrete function and
/// argument types to be stored and called through a common interface.
///
/// It is used internally by the router and is not part of the public API.
pub(crate) trait ErasedHandler: Send + Sync {
    /// Extracts the handler arguments and invokes the handler.
    ///
    /// The returned future borrows the handler, request, and payload
    /// for the duration of request processing.
    fn call<'a>(&'a self, req: &'a HttpRequest, payload: &'a mut Payload) -> HandlerFuture<'a>;

    /// Creates a boxed clone of this handler.
    fn clone_box(&self) -> Box<dyn ErasedHandler>;
}

/// Adapts a typed handler into the erased handler interface.
///
/// The adapter stores the original handler and the type of its extracted
/// arguments. It connects the handler to the request-processing pipeline
/// by extracting its arguments, invoking it, and converting its output
/// into a type-erased HTTP response.
///
/// This type is used internally when registering endpoints.
pub(crate) struct HandlerAdapter<F, Args> {
    handler: F,
    _args: std::marker::PhantomData<fn() -> Args>,
}

impl<F, Args> HandlerAdapter<F, Args>
where
    F: Clone + Send + Sync + 'static,
{
    /// Creates an adapter around the supplied handler.
    pub fn new(handler: F) -> Self {
        Self {
            handler,
            _args: std::marker::PhantomData,
        }
    }
}

impl<F, Args, R> ErasedHandler for HandlerAdapter<F, Args>
where
    F: Handler<Args> + Send + Sync,
    Args: Extract + 'static,
    Args::Error: Into<UnirouteError>,
    R: ToResponse + 'static,
    F: Handler<Args, Output = R>,
    R::Body: http_body::Body<Data = Bytes> + 'static,
    <R::Body as http_body::Body>::Error: Into<UnirouteError>,
{
    /// Extracts the handler arguments, invokes the handler, and converts
    /// its output into a response with a boxed body.
    fn call<'a>(&'a self, req: &'a HttpRequest, payload: &'a mut Payload) -> HandlerFuture<'a> {
        Box::pin(async move {
            // Extract the arguments required by the handler.
            let args = Args::extract(req, payload).await.map_err(Into::into)?;

            // Invoke the handler and convert its output into an HTTP response.
            let response = self.handler.call(args).await.to_response();

            // Preserve the response metadata while erasing its body type.
            let (parts, body) = response.into_parts();

            let body: BoxBody = Box::pin(http_body_util::BodyExt::map_err(body, Into::into));

            Ok(HttpResponse::from_response(http::Response::from_parts(
                parts, body,
            )))
        })
    }

    /// Creates a boxed clone of this adapter.
    fn clone_box(&self) -> Box<dyn ErasedHandler> {
        Box::new(Self {
            handler: self.handler.clone(),
            _args: std::marker::PhantomData,
        })
    }
}

// -------------------- Router utilities --------------------

/// The result of looking up a route and its HTTP method.
///
/// This is used internally by the router to distinguish between a
/// matching handler, a matching path with an unsupported method,
/// and a path that does not exist.
pub(crate) enum HandlerMatch<'a> {
    /// A handler was found for the requested path and method.
    Found(&'a dyn ErasedHandler),

    /// The path exists, but the requested method is not registered.
    ///
    /// Contains the methods registered for that path.
    MethodNotAllowed(Vec<Method>),

    /// No route matched the requested path.
    NotFound,
}
