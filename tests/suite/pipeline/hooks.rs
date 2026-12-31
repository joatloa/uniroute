use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use serde::Deserialize;
use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, Next, OnRequest, Router, StatusCode,
    UnirouteError, extract::Query, test,
};

use crate::support::text;

#[derive(Deserialize)]
struct Page {
    #[allow(dead_code)]
    page: u32,
}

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
async fn on_response_runs_once_for_every_response() {
    // ----- Setup
    let calls = Arc::new(AtomicUsize::new(0));
    let hook_calls = calls.clone();
    let get = |path| Endpoint::path(path).method(Method::GET);

    let router = Router::new()
        .on_request(|request, payload| async move {
            match request.path() {
                "/early" => OnRequest::Response(HttpResponse::Accepted().finish()),
                _ => OnRequest::Request { request, payload },
            }
        })
        .middleware(|request: HttpRequest, payload, next: Next| async move {
            match request.path() {
                "/middleware" => Ok(HttpResponse::Forbidden().finish()),
                "/error" => Err(UnirouteError::User("failure".into())),
                _ => next.call(request, payload).await,
            }
        })
        .on_error(|error, _| async move { HttpResponse::build(error.status()).finish() })
        .on_response(move |mut response, request| {
            hook_calls.fetch_add(1, Ordering::SeqCst);
            async move {
                let path = request.path().parse().unwrap();
                response.headers_mut().insert("x-path", path);
                response
            }
        })
        .endpoint(get("/handler").handler(|| async { "ok" }))
        .unwrap()
        .endpoint(get("/query").handler(|_: Query<Page>| async { "ok" }))
        .unwrap();

    for (path, status) in [
        ("/handler", StatusCode::OK),
        ("/query", StatusCode::BAD_REQUEST),
        ("/early", StatusCode::ACCEPTED),
        ("/middleware", StatusCode::FORBIDDEN),
        ("/error", StatusCode::INTERNAL_SERVER_ERROR),
        ("/missing", StatusCode::NOT_FOUND),
    ] {
        // ----- Execute Request
        let before = calls.load(Ordering::SeqCst);
        let request = test::TestRequest::get().uri(path);
        let response = test::call_service(&router, request).await.unwrap();

        // ----- Verify Response
        assert_eq!(response.status(), status, "{path}");
        assert_eq!(response.headers()["x-path"], path);
        assert_eq!(calls.load(Ordering::SeqCst), before + 1, "{path}");
    }

    // ----- Wrong Method
    let request = test::TestRequest::post().uri("/handler");
    let response = test::call_service(&router, request).await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(response.headers().contains_key("x-path"));
}

#[tokio::test]
async fn on_response_cannot_add_a_body_to_head() {
    // ----- Setup
    let router = Router::new().on_response(|_, _| async { "replaced" });
    let request = test::TestRequest::default().method(Method::HEAD);

    // ----- Execute Request
    let response = test::call_service(&router, request).await.unwrap();

    // ----- Verify Response
    assert_eq!(response.headers()["content-length"], "8");
    assert_eq!(text(response).await, "");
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
