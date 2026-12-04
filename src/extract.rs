// -------------------- Extract Trait --------------------

use std::{
    collections::HashMap,
    convert::Infallible,
    future::{Future, Ready, ready},
    marker::PhantomData,
    ops::{Deref, DerefMut},
    pin::Pin,
    task::{Context, Poll},
};

use bytes::Bytes;
use pin_project_lite::pin_project;

use crate::{BoxError, Extensions, Payload};

pub trait Extract: Sized {
    type Error;
    type Future: Future<Output = Result<Self, Self::Error>>;

    fn extract(
        parts: &http::request::Parts,
        payload: &mut Payload,
        extensions: &Extensions,
        app_data: &Extensions,
    ) -> Self::Future;
}

// -------------------- Implementations - Standard Types --------------------

// ----- Option

impl<T> Extract for Option<T>
where
    T: Extract,
{
    type Error = Infallible;
    type Future = OptionFuture<T::Future>;

    fn extract(
        parts: &http::request::Parts,
        payload: &mut Payload,
        extensions: &Extensions,
        app_data: &Extensions,
    ) -> Self::Future {
        OptionFuture {
            future: T::extract(parts, payload, extensions, app_data),
        }
    }
}

pin_project! {
    pub struct OptionFuture<F> {
        #[pin]
        future: F,
    }
}

impl<F, T, E> Future for OptionFuture<F>
where
    F: Future<Output = Result<T, E>>,
{
    type Output = Result<Option<T>, Infallible>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        match this.future.poll(cx) {
            Poll::Ready(Ok(value)) => Poll::Ready(Ok(Some(value))),
            Poll::Ready(Err(_)) => Poll::Ready(Ok(None)),
            Poll::Pending => Poll::Pending,
        }
    }
}

// ----- Result

impl<T, E> Extract for Result<T, E>
where
    T: Extract,
    T::Error: Into<E>,
{
    type Error = Infallible;
    type Future = ResultFuture<T::Future, E>;

    fn extract(
        parts: &http::request::Parts,
        payload: &mut Payload,
        extensions: &Extensions,
        app_data: &Extensions,
    ) -> Self::Future {
        ResultFuture {
            future: T::extract(parts, payload, extensions, app_data),
            _marker: PhantomData,
        }
    }
}

pin_project! {
    pub struct ResultFuture<F, E> {
        #[pin]
        future: F,
        _marker: PhantomData<E>,
    }
}

impl<F, T, E, InnerError> Future for ResultFuture<F, E>
where
    F: Future<Output = Result<T, InnerError>>,
    InnerError: Into<E>,
{
    type Output = Result<Result<T, E>, Infallible>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        match this.future.poll(cx) {
            Poll::Ready(result) => Poll::Ready(Ok(result.map_err(Into::into))),
            Poll::Pending => Poll::Pending,
        }
    }
}

// ----- Method

impl Extract for http::Method {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        parts: &http::request::Parts,
        _: &mut Payload,
        _: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        ready(Ok(parts.method.clone()))
    }
}

// ----- URI

impl Extract for http::Uri {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        parts: &http::request::Parts,
        _: &mut Payload,
        _: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        ready(Ok(parts.uri.clone()))
    }
}

// ----- Unit

impl Extract for () {
    type Error = Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        _: &http::request::Parts,
        _: &mut Payload,
        _: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        ready(Ok(()))
    }
}

// -------------------- Implementations - Uniroute Extractors --------------------

// ----- Extension
pub struct Extension<T>(pub T);

impl<T> Deref for Extension<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for Extension<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> Extract for Extension<T>
where
    T: Clone + Send + Sync + 'static,
{
    type Error = BoxError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        _: &http::request::Parts,
        _: &mut Payload,
        extensions: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        ready(
            extensions
                .get::<T>()
                .cloned()
                .map(Extension)
                .ok_or_else(|| {
                    Box::new(std::io::Error::other("Request extension not found")) as BoxError
                }),
        )
    }
}
// ----- App Data
pub struct AppData<T>(pub T);

impl<T> Deref for AppData<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for AppData<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> Extract for AppData<T>
where
    T: Clone + Send + Sync + 'static,
{
    type Error = BoxError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        _: &http::request::Parts,
        _: &mut Payload,
        _: &Extensions,
        app_data: &Extensions,
    ) -> Self::Future {
        ready(app_data.get::<T>().cloned().map(AppData).ok_or_else(|| {
            Box::new(std::io::Error::other("Application data not found")) as BoxError
        }))
    }
}

// ----- Query Params
pub struct QueryParams<T>(pub T);

impl<T> Deref for QueryParams<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for QueryParams<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> Extract for QueryParams<T>
where
    T: serde::de::DeserializeOwned,
{
    type Error = BoxError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        parts: &http::request::Parts,
        _: &mut Payload,
        _: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        let query = parts.uri.query().unwrap_or("");

        ready(
            serde_urlencoded::from_str(query)
                .map(QueryParams)
                .map_err(Into::into),
        )
    }
}

// ----- Path Params
pub struct PathParams<T>(pub T);

impl<T> Deref for PathParams<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for PathParams<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> Extract for PathParams<T>
where
    T: serde::de::DeserializeOwned,
{
    type Error = BoxError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(
        _: &http::request::Parts,
        _: &mut Payload,
        extensions: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        let result = extensions
            .get::<HashMap<String, String>>()
            .ok_or_else(|| Box::new(std::io::Error::other("Path parameters not found")) as BoxError)
            .and_then(|params| {
                serde_urlencoded::from_str::<T>(&serde_urlencoded::to_string(params)?)
                    .map(PathParams)
                    .map_err(Into::into)
            });

        ready(result)
    }
}

// ----- Json Body
pub struct JsonBody<T>(pub T);

impl<T> Deref for JsonBody<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for JsonBody<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> Extract for JsonBody<T>
where
    T: serde::de::DeserializeOwned + 'static,
{
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>>>>;

    fn extract(
        _: &http::request::Parts,
        payload: &mut Payload,
        _: &Extensions,
        _: &Extensions,
    ) -> Self::Future {
        use http_body_util::BodyExt;

        let empty = http_body_util::Empty::<Bytes>::new().map_err(|never| match never {});

        let payload = std::mem::replace(payload, Box::pin(empty));

        Box::pin(async move {
            let body = payload.collect().await?.to_bytes();
            let value = serde_json::from_slice(&body)?;

            Ok(JsonBody(value))
        })
    }
}

// -------------------- Implementations - Tuples --------------------

pin_project! {
    #[project = ExtractProj]
    #[project_replace = ExtractReplaceProj]
    enum ExtractFuture<Fut, Output> {
        Future {
            #[pin]
            fut: Fut,
        },
        Done {
            output: Output,
        },
        Empty,
    }
}

#[doc(hidden)]
#[allow(non_snake_case)]
mod tuple_extract {
    use super::*;

    macro_rules! tuple_extract {
        ($fut:ident; $($T:ident),+) => {
            impl<$($T: Extract + 'static),+> Extract for ($($T,)+)
            where
                $(
                    $T::Error: Into<BoxError>,
                )+
            {
                type Error = BoxError;
                type Future = $fut<$($T),+>;

                fn extract(
                    parts: &http::request::Parts,
                    payload: &mut Payload,
                    extensions: &Extensions,
                    app_data: &Extensions,
                ) -> Self::Future {
                    $fut {
                        $(
                            $T: ExtractFuture::Future {
                                fut: $T::extract(
                                    parts,
                                    payload,
                                    extensions,
                                    app_data,
                                ),
                            },
                        )+
                    }
                }
            }

            pin_project! {
                pub struct $fut<$($T: Extract),+> {
                    $(
                        #[pin]
                        $T: ExtractFuture<$T::Future, $T>,
                    )+
                }
            }

            impl<$($T: Extract),+> Future for $fut<$($T),+>
            where
                $(
                    $T::Error: Into<BoxError>,
                )+
            {
                type Output = Result<($($T,)+), BoxError>;

                fn poll(
                    self: Pin<&mut Self>,
                    cx: &mut Context<'_>,
                ) -> Poll<Self::Output> {
                    let mut this = self.project();

                    let mut ready = true;

                    $(
                        match this.$T.as_mut().project() {
                            ExtractProj::Future { fut } => {
                                match fut.poll(cx) {
                                    Poll::Ready(Ok(output)) => {
                                        let _ = this.$T
                                            .as_mut()
                                            .project_replace(
                                                ExtractFuture::Done { output },
                                            );
                                    }
                                    Poll::Ready(Err(err)) => {
                                        return Poll::Ready(Err(err.into()));
                                    }
                                    Poll::Pending => {
                                        ready = false;
                                    }
                                }
                            }
                            ExtractProj::Done { .. } => {}
                            ExtractProj::Empty => {
                                unreachable!("Extract polled after completion");
                            }
                        }
                    )+

                    if ready {
                        Poll::Ready(Ok((
                            $(
                                match this.$T.project_replace(
                                    ExtractFuture::Empty,
                                ) {
                                    ExtractReplaceProj::Done { output } => output,
                                    _ => unreachable!(
                                        "Extractor future was not completed"
                                    ),
                                },
                            )+
                        )))
                    } else {
                        Poll::Pending
                    }
                }
            }
        };
    }

    tuple_extract! { TupleExtract1; A }
    tuple_extract! { TupleExtract2; A, B }
    tuple_extract! { TupleExtract3; A, B, C }
    tuple_extract! { TupleExtract4; A, B, C, D }
    tuple_extract! { TupleExtract5; A, B, C, D, E }
    tuple_extract! { TupleExtract6; A, B, C, D, E, F }
    tuple_extract! { TupleExtract7; A, B, C, D, E, F, G }
    tuple_extract! { TupleExtract8; A, B, C, D, E, F, G, H }
    tuple_extract! { TupleExtract9; A, B, C, D, E, F, G, H, I }
    tuple_extract! { TupleExtract10; A, B, C, D, E, F, G, H, I, J }
    tuple_extract! { TupleExtract11; A, B, C, D, E, F, G, H, I, J, K }
    tuple_extract! { TupleExtract12; A, B, C, D, E, F, G, H, I, J, K, L }
}
