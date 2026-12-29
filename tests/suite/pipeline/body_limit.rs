use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use bytes::Bytes;
use http_body::Body;
use http_body_util::{BodyExt, StreamBody};
use uniroute::{
    Endpoint, HttpRequest, Method, OnRequest, Payload, PayloadTooLarge, Router, StatusCode,
    UnirouteError, extract::Json, test,
};

use crate::common::TakePayload;

// -------------------- Helpers --------------------

fn echo(path: &str) -> Endpoint {
    Endpoint::path(path)
        .method(Method::POST)
        .handler(|Json(text): Json<String>| async move { text })
}

/// A JSON string whose encoding has exactly this many bytes.
fn request(path: &'static str, bytes: usize) -> test::TestRequest {
    test::TestRequest::post()
        .uri(path)
        .set_json("x".repeat(bytes - 2))
}

async fn status(router: &Router, request: test::TestRequest) -> StatusCode {
    test::call_service(router, request).await.unwrap().status()
}

// -------------------- Limits --------------------

#[tokio::test]
async fn the_default_is_two_mebibytes() {
    let router = Router::new().endpoint(echo("/")).unwrap();
    let limit = 2 * 1024 * 1024;

    assert_eq!(status(&router, request("/", limit)).await, StatusCode::OK);
    assert_eq!(
        status(&router, request("/", limit + 1)).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[tokio::test]
async fn endpoints_override_the_router() {
    let router = Router::new()
        .body_limit(10)
        .endpoint(echo("/default"))
        .unwrap()
        .endpoint(echo("/more").body_limit(100))
        .unwrap()
        .endpoint(echo("/less").body_limit(5))
        .unwrap();

    for (path, limit) in [("/default", 10), ("/more", 100), ("/less", 5)] {
        assert_eq!(status(&router, request(path, limit)).await, StatusCode::OK);
        assert_eq!(
            status(&router, request(path, limit + 1)).await,
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
}

#[tokio::test]
async fn nested_routers_keep_their_limit() {
    let router = Router::new()
        .nest(
            "/nested",
            Router::new().body_limit(5).endpoint(echo("/")).unwrap(),
        )
        .unwrap();

    assert_eq!(
        status(&router, request("/nested", 6)).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[tokio::test]
async fn error_handlers_receive_the_error() {
    let router = Router::new()
        .body_limit(10)
        .on_error(|error: UnirouteError, _: HttpRequest| async move {
            format!(
                "limit {}",
                error.downcast_ref::<PayloadTooLarge>().unwrap().limit()
            )
        })
        .endpoint(echo("/"))
        .unwrap();

    let body = test::call_and_read_body(&router, request("/", 11)).await;
    assert_eq!(body.unwrap(), "limit 10");
}

#[tokio::test]
async fn unread_bodies_are_not_limited() {
    let router = Router::new()
        .body_limit(1)
        .endpoint(
            Endpoint::path("/")
                .method(Method::POST)
                .handler(|| async { "ignored" }),
        )
        .unwrap();

    assert_eq!(status(&router, request("/", 100)).await, StatusCode::OK);
}

// -------------------- Streaming --------------------

/// Reads a body of ten-byte chunks, and returns how many were produced.
async fn chunks_read(content_length: Option<&'static str>) -> usize {
    let produced = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&produced);
    let router = Router::new().body_limit(25).endpoint(echo("/")).unwrap();

    let chunks = futures_util::stream::iter(std::iter::repeat_with(move || {
        counter.fetch_add(1, Ordering::Relaxed);
        Ok::<_, UnirouteError>(http_body::Frame::data(Bytes::from_static(b"0123456789")))
    }));
    let body: Payload = Box::pin(StreamBody::new(chunks));

    // The testing utilities only send complete bodies, so another router is used
    // to get a request.
    let slot = Arc::new(std::sync::Mutex::new(Some(body)));
    let outer = Router::new().on_request(move |request, _| {
        let payload = slot.lock().unwrap().take().unwrap();
        async move { OnRequest::Request { request, payload } }
    });
    let captured = Arc::new(std::sync::Mutex::new(None));
    let sink = Arc::clone(&captured);
    let outer = outer
        .endpoint(Endpoint::path("/").method(Method::POST).handler(
            move |request: HttpRequest, TakePayload(payload): TakePayload| {
                *sink.lock().unwrap() = Some((request, payload));
                async { "" }
            },
        ))
        .unwrap();
    let mut request = test::TestRequest::post();
    if let Some(length) = content_length {
        request = request.insert_header(("content-length", length));
    }
    test::call_service(&outer, request).await.unwrap();

    let (request, payload) = captured.lock().unwrap().take().unwrap();
    let response = router.handle(request, payload).await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

    produced.load(Ordering::Relaxed)
}

#[tokio::test]
async fn reading_stops_at_the_limit() {
    assert_eq!(chunks_read(None).await, 3);
    // A declared length is rejected before anything is read.
    assert_eq!(chunks_read(Some("30")).await, 0);
}

#[tokio::test]
async fn a_failed_body_ends() {
    // ----- Setup
    let router = Router::new()
        .body_limit(3)
        .endpoint(Endpoint::path("/").method(Method::POST).handler(
            |TakePayload(mut body): TakePayload| async move {
                assert_eq!(body.size_hint().exact(), Some(4));
                assert!(!body.is_end_stream());

                let error = body.frame().await.unwrap().unwrap_err();
                assert!(error.downcast_ref::<PayloadTooLarge>().is_some());
                assert!(body.is_end_stream());
                assert!(body.frame().await.is_none());
                "checked"
            },
        ))
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::post().set_payload("four");
    let body = test::call_and_read_body(&router, request).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "checked");
}
