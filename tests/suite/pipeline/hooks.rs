use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use uniroute::{Endpoint, HttpResponse, Method, OnRequest, Router, StatusCode, test};

// -------------------- On Request --------------------

#[tokio::test]
async fn on_request_can_short_circuit() {
    // ----- Setup
    let router = Router::new().on_request(|_request, _payload| async {
        OnRequest::Response(HttpResponse::Unauthorized().finish())
    });

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/not-registered"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn on_request_can_continue() {
    // ----- Setup
    let router = Router::new()
        .on_request(|request, payload| async move { OnRequest::Request { request, payload } })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "continued" }),
        )
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"continued");
}

// -------------------- On Response --------------------

#[tokio::test]
async fn on_response_runs_after_successful_handler() {
    // ----- Setup
    let calls = Arc::new(AtomicUsize::new(0));
    let hook_calls = calls.clone();

    let router = Router::new()
        .on_response(move |response, _request| {
            let calls = hook_calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                response
            }
        })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    // ----- Execute request
    let _ = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Hook Execution
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn on_response_does_not_run_for_404() {
    // ----- Setup
    let calls = Arc::new(AtomicUsize::new(0));
    let hook_calls = calls.clone();

    let router = Router::new().on_response(move |response, _request| {
        let calls = hook_calls.clone();
        async move {
            calls.fetch_add(1, Ordering::SeqCst);
            response
        }
    });

    // ----- Execute request
    let _ = test::call_service(&router, test::TestRequest::get().uri("/missing"))
        .await
        .unwrap();

    // ----- Verify Hook Execution
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn on_response_can_replace_the_response() {
    // ----- Setup
    let router = Router::new()
        .on_response(|response, request| async move {
            format!("{} {}", response.status().as_u16(), request.path())
        })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { HttpResponse::Conflict().finish() }),
        )
        .unwrap();

    // ----- Execute Request
    let body = test::call_and_read_body(&router, test::TestRequest::get()).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "409 /");
}
