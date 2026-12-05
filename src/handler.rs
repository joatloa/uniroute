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

pub(crate) type HandlerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + 'a>>;

pub trait Handler<Args>: Clone + 'static {
    type Output;
    type Future: Future<Output = Self::Output>;

    fn call(&self, args: Args) -> Self::Future;
}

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
pub(crate) trait ErasedHandler: Send + Sync {
    fn call<'a>(&'a self, req: &'a HttpRequest, payload: &'a mut Payload) -> HandlerFuture<'a>;
    fn clone_box(&self) -> Box<dyn ErasedHandler>;
}

pub(crate) struct HandlerAdapter<F, Args> {
    handler: F,
    _args: std::marker::PhantomData<fn() -> Args>,
}

impl<F, Args> HandlerAdapter<F, Args>
where
    F: Clone + Send + Sync + 'static,
{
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
    fn call<'a>(&'a self, req: &'a HttpRequest, payload: &'a mut Payload) -> HandlerFuture<'a> {
        Box::pin(async move {
            let args = Args::extract(req, payload).await.map_err(Into::into)?;

            let response = self.handler.call(args).await.to_response();

            let (parts, body) = response.into_parts();

            let body: BoxBody = Box::pin(http_body_util::BodyExt::map_err(body, Into::into));

            Ok(HttpResponse::from_response(http::Response::from_parts(
                parts, body,
            )))
        })
    }
    fn clone_box(&self) -> Box<dyn ErasedHandler> {
        Box::new(Self {
            handler: self.handler.clone(),
            _args: std::marker::PhantomData,
        })
    }
}

// -------------------- Router utilities --------------------
pub(crate) enum HandlerMatch<'a> {
    Found(&'a dyn ErasedHandler),
    MethodNotAllowed(Vec<Method>),
    NotFound,
}
