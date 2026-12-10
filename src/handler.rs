//! Handler traits and internal adapters for executing endpoint handlers.
//!
//! Uniroute handlers are asynchronous functions that receive arguments
//! through the [`Extract`] trait and return values that can be converted
//! into HTTP responses through [`ToResponse`].
//!
//! The [`Handler`] trait provides a common interface for supported
//! function signatures. Internally, handlers are adapted into an erased
//! representation so endpoints with different handler types can be stored
//! and executed by the router.

use std::{future::Future, pin::Pin};

use crate::{
    HttpResponse, ToResponse,
    error::UnirouteError,
    extract::Extract,
    request::HttpRequest,
    types::{BoxBody, Payload},
};

/// A boxed future returned by an erased handler.
///
/// The future resolves to either an [`HttpResponse`] with a type-erased
/// [`BoxBody`] or a [`UnirouteError`].
///
/// The future is pinned and `Send` so it can be used by Uniroute's
/// asynchronous request-processing pipeline.
pub(crate) type HandlerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + Send + 'a>>;

/// Defines how a handler receives its arguments and produces an output.
///
/// A handler is a cloneable function that accepts a tuple of arguments
/// and returns a future. Its arguments are typically request extractors
/// implementing [`Extract`].
///
/// Uniroute implements this trait for asynchronous functions accepting
/// between zero and twelve arguments. The arguments are supplied as a
/// tuple when [`call`](Self::call) is invoked.
///
/// Handler functions must be `Clone + 'static`, and their returned futures
/// must implement `Send`.
///
/// This trait is primarily used internally to adapt handler functions
/// into the request-processing pipeline. In normal application code,
/// handlers are usually registered through an endpoint rather than
/// invoking this trait directly.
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
/// fn assert_handler<F: Handler<(String,)>>(_: F) {}
///
/// assert_handler(greet);
/// ```
pub trait Handler<Args>: Clone + 'static {
    /// The value produced when the handler's future completes.
    ///
    /// The value must implement [`ToResponse`] so it can be converted
    /// into an HTTP response.
    type Output: ToResponse;

    /// The future returned by the handler.
    ///
    /// The future must implement `Send` so it can be used by Uniroute's
    /// asynchronous request-processing pipeline.
    type Future: Future<Output = Self::Output> + Send;

    /// Calls the handler with the supplied arguments.
    ///
    /// The arguments are passed as a tuple matching the handler's
    /// function signature.
    fn call(&self, args: Args) -> Self::Future;
}

// Implements Handler for functions accepting tuples of arguments.
// Supports zero through twelve arguments.
macro_rules! factory_tuple {
    ($($param:ident)*) => {
        impl<Func, Fut, $($param,)*> Handler<($($param,)*)> for Func
        where
            Func: Fn($($param),*) -> Fut + Clone + 'static,
            Fut: Future + Send,
            Fut::Output: ToResponse,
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
/// argument types to be stored and invoked through a common interface.
///
/// It is used internally by the router and is not part of the public API.
pub(crate) trait ErasedHandler: Send + Sync {
    /// Extracts the handler arguments and invokes the handler.
    ///
    /// The returned future borrows the handler, request, and mutable
    /// payload for the duration of request processing.
    ///
    /// Extraction failures are represented by [`UnirouteError`]. Handler
    /// outputs are converted through [`ToResponse`]; a handler's `Result::Err`
    /// is therefore a response value rather than a pipeline error.
    fn call<'a>(&'a self, req: &'a HttpRequest, payload: &'a mut Payload) -> HandlerFuture<'a>;

    /// Creates a boxed clone of this handler.
    ///
    /// This allows erased handlers to be cloned without knowing their
    /// concrete types.
    fn clone_box(&self) -> Box<dyn ErasedHandler>;
}

/// Adapts a typed handler into the erased handler interface.
///
/// The adapter stores the original handler and uses its argument type
/// to determine which extractors must run before invocation.
///
/// When called, the adapter:
///
/// 1. Extracts the handler's arguments from the request and payload.
/// 2. Invokes the original handler with the extracted arguments.
/// 3. Converts the handler's output into an HTTP response using
///    [`ToResponse`].
/// 4. Erases the concrete response body type into [`BoxBody`].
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
    ///
    /// The argument type is recorded through [`std::marker::PhantomData`]
    /// and does not require storing an instance of the argument type.
    pub fn new(handler: F) -> Self {
        Self {
            handler,
            _args: std::marker::PhantomData,
        }
    }
}

impl<F, Args> ErasedHandler for HandlerAdapter<F, Args>
where
    F: Handler<Args> + Send + Sync,
    Args: Extract + Send + 'static,
    Args::Error: Into<UnirouteError>,
{
    /// Extracts the handler arguments, invokes the handler, and converts
    /// its output into a response with a boxed body.
    fn call<'a>(&'a self, req: &'a HttpRequest, payload: &'a mut Payload) -> HandlerFuture<'a> {
        Box::pin(async move {
            let args = Args::extract(req, payload).await.map_err(Into::into)?;

            let response = self.handler.call(args).await.to_response();

            // Erase the concrete body type without dropping Uniroute response
            // metadata, including any originating construction error.
            let response = response.map_body(|_, body| {
                Box::pin(http_body_util::BodyExt::map_err(body, Into::into)) as BoxBody
            });

            Ok(response)
        })
    }

    /// Creates a boxed clone of this adapter.
    ///
    /// The underlying handler is cloned, while the argument type marker
    /// is recreated.
    fn clone_box(&self) -> Box<dyn ErasedHandler> {
        Box::new(Self {
            handler: self.handler.clone(),
            _args: std::marker::PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc};

    use bytes::Bytes;
    use http_body_util::{BodyExt, Empty};

    use super::{ErasedHandler, HandlerAdapter};
    use crate::{
        Extensions, HttpRequest, HttpResponse, RequestHead, UnirouteError,
        types::Payload,
    };

    #[tokio::test]
    async fn handler_body_erasure_preserves_response_error() {
        let handler = HandlerAdapter::<_, ()>::new(|| async {
            HttpResponse::from_error(UnirouteError::Internal(Box::new(
                std::io::Error::other("response construction failed"),
            )))
        });

        let request = HttpRequest::new(
            RequestHead::default(),
            Arc::new(Extensions::new()),
            HashMap::new(),
        );
        let mut payload: Payload = Box::pin(
            Empty::<Bytes>::new().map_err(|never| match never {}),
        );

        let response = handler.call(&request, &mut payload).await.unwrap();

        assert_eq!(response.status(), http::StatusCode::INTERNAL_SERVER_ERROR);
        assert!(response.error().is_some());
    }
}
