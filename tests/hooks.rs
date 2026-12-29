use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use uniroute::{Endpoint, HttpResponse, Method, OnRequest, Router, StatusCode, test};

// -------------------- Request and Response Hooks --------------------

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
async fn on_error_converts_handler_error_to_response() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_error, _request| async { HttpResponse::InternalServerError().body("handled") })
        .middleware(|_request, _payload, _next| async {
            Err(uniroute::UnirouteError::User(Box::new(
                std::io::Error::other("failure"),
            )))
        });

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        test::read_body(response).await.unwrap().as_ref(),
        b"handled"
    );
}
