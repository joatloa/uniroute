mod common;

use actix_web::{http::StatusCode, test};
use http::Method;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use uniroute::{Endpoint, HttpResponse, OnRequest, Router};

// -------------------- Request and Response Hooks --------------------

#[actix_web::test]
async fn on_request_can_short_circuit() {
    // ----- Setup
    let router = Router::new().on_request(|_request, _payload| async {
        Ok(OnRequest::Response(HttpResponse::Unauthorized().finish()))
    });

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get().uri("/not-registered").to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[actix_web::test]
async fn on_request_can_continue() {
    // ----- Setup
    let router = Router::new()
        .on_request(|request, payload| async move { Ok(OnRequest::Request { request, payload }) })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "continued" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"continued");
}

#[actix_web::test]
async fn on_response_runs_after_successful_handler() {
    // ----- Setup
    let calls = Arc::new(AtomicUsize::new(0));
    let hook_calls = calls.clone();

    let router = Router::new()
        .on_response(move |response, _request| {
            let calls = hook_calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(response)
            }
        })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let _ = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Hook Execution
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[actix_web::test]
async fn on_response_does_not_run_for_404() {
    // ----- Setup
    let calls = Arc::new(AtomicUsize::new(0));
    let hook_calls = calls.clone();

    let router = Router::new().on_response(move |response, _request| {
        let calls = hook_calls.clone();
        async move {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(response)
        }
    });

    let app = init_app!(router);

    // ----- Execute request
    let _ = test::call_service(&app, test::TestRequest::get().uri("/missing").to_request()).await;

    // ----- Verify Hook Execution
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[actix_web::test]
async fn on_error_converts_handler_error_to_response() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_error, _request| async { HttpResponse::InternalServerError().body("handled") })
        .middleware(|_request, _payload, _next| async {
            Err(uniroute::UnirouteError::User(Box::new(
                std::io::Error::other("failure"),
            )))
        });

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(test::read_body(response).await.as_ref(), b"handled");
}
