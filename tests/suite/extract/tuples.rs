use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use uniroute::{
    Endpoint, HttpRequest, Method, Payload, Router, UnirouteError, Uri,
    extract::{Data, Extract},
    test,
};

// -------------------- Types --------------------

/// An extractor that is only ready when polled again.
struct Slow;

struct SlowFuture {
    polled: bool,
}

impl Extract for Slow {
    type Error = UnirouteError;
    type Future = SlowFuture;

    fn extract(_: &HttpRequest, _: &mut Payload) -> Self::Future {
        SlowFuture { polled: false }
    }
}

impl Future for SlowFuture {
    type Output = Result<Slow, UnirouteError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        if self.polled {
            return Poll::Ready(Ok(Slow));
        }

        self.polled = true;
        context.waker().wake_by_ref();
        Poll::Pending
    }
}

// -------------------- Tuples --------------------

#[tokio::test]
async fn supports_tuple_extractors() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/tuple").method(Method::GET).handler(
            |(method, req): (http::Method, uniroute::HttpRequest)| async move {
                format!("{} {}", method, req.path())
            },
        ))
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/tuple"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"GET /tuple");
}

#[tokio::test]
async fn waits_for_every_extractor() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |uri: Uri,
             _: Slow,
             (): (),
             optional: Option<Slow>,
             result: Result<Slow, UnirouteError>| async move {
                format!("{uri} {} {}", optional.is_some(), result.is_ok())
            },
        ))
        .unwrap();

    // ----- Execute Request
    let body = test::call_and_read_body(&router, test::TestRequest::get()).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "/ true true");
}

#[tokio::test]
async fn one_failure_fails_the_tuple() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|_: Slow, _: Data<u32>| async { "unreachable" }),
        )
        .unwrap();

    // ----- Execute Request
    let result = test::call_service(&router, test::TestRequest::get()).await;

    // ----- Verify Error
    assert!(matches!(result, Err(UnirouteError::Extractor(_))));
}
