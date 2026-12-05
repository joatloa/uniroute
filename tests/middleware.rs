mod common;

use actix_web::{http::StatusCode, test};
use http::{HeaderValue, Method, header::HeaderName};
use std::sync::{Arc, Mutex};
use uniroute::{Endpoint, HttpRequest, HttpResponse, Next, Payload, Router, UnirouteError};

// -------------------- Middleware --------------------

#[actix_web::test]
async fn router_middleware_runs_in_registration_order() {
    // ----- Setup
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let first_events = events.clone();
    let second_events = events.clone();

    let router = Router::new()
        .middleware(move |req: HttpRequest, payload: Payload, next: Next| {
            let events = first_events.clone();
            async move {
                events.lock().unwrap().push("first-in".into());

                let response = next.call(req, payload).await?;

                events.lock().unwrap().push("first-out".into());
                Ok(response)
            }
        })
        .middleware(move |req: HttpRequest, payload: Payload, next: Next| {
            let events = second_events.clone();
            async move {
                events.lock().unwrap().push("second-in".into());

                let response = next.call(req, payload).await?;

                events.lock().unwrap().push("second-out".into());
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

    // ----- Verify Execution Order
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            "first-in".to_owned(),
            "second-in".to_owned(),
            "second-out".to_owned(),
            "first-out".to_owned()
        ]
    );
}

#[actix_web::test]
async fn router_middleware_can_short_circuit() {
    // ----- Setup
    let router = Router::new().middleware(|_req, _payload, _next| async {
        Ok(HttpResponse::Forbidden().body("blocked"))
    });

    let app = init_app!(router);

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/anything").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(test::read_body(response).await.as_ref(), b"blocked");
}

#[actix_web::test]
async fn middleware_wraps_not_found_response() {
    // ----- Setup
    let router = Router::new().middleware(|req, payload, next| async move {
        let mut response = next.call(req, payload).await?;

        response.headers_mut().insert(
            HeaderName::from_static("x-wrapped"),
            HeaderValue::from_static("yes"),
        );

        Ok(response)
    });

    let app = init_app!(router);

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/missing").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers().get("x-wrapped").unwrap(), "yes");
}

#[actix_web::test]
async fn endpoint_middleware_runs_around_handler() {
    // ----- Setup
    let events = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let middleware_events = events.clone();

    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .middleware(move |req, payload, next| {
                    let events = middleware_events.clone();
                    async move {
                        events.lock().unwrap().push("before");

                        let response = next.call(req, payload).await?;

                        events.lock().unwrap().push("after");
                        Ok(response)
                    }
                })
                .handler({
                    let events = events.clone();
                    move || {
                        let events = events.clone();
                        async move {
                            events.lock().unwrap().push("handler");
                            "ok"
                        }
                    }
                }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let _ = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Execution Order
    assert_eq!(*events.lock().unwrap(), ["before", "handler", "after"]);
}

#[allow(dead_code)]
fn middleware_signature_compiles(_: HttpRequest, _: Payload, _: Next) -> Result<(), UnirouteError> {
    Ok(())
}
