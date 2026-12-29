use std::sync::{Arc, Mutex};

use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, Next, Payload, Router, StatusCode,
    header::{HeaderName, HeaderValue},
    test,
};

use crate::support::{answer, named, text};

// -------------------- Router Middleware --------------------

#[tokio::test]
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

    // ----- Execute request
    let _ = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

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

#[tokio::test]
async fn router_middleware_can_short_circuit() {
    // ----- Setup
    let router = Router::new().middleware(|_req, _payload, _next| async {
        Ok(HttpResponse::Forbidden().body("blocked"))
    });

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/anything"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        test::read_body(response).await.unwrap().as_ref(),
        b"blocked"
    );
}

#[tokio::test]
async fn middleware_can_short_circuit() {
    let router = Router::new()
        .middleware(
            |req: HttpRequest, payload: Payload, next: Next| async move {
                if req.headers().get("authorization").is_none() {
                    return Ok(HttpResponse::Unauthorized().body("denied"));
                }
                next.call(req, payload).await
            },
        )
        .endpoint(
            Endpoint::path("/private")
                .method(Method::GET)
                .handler(|| async { "secret" }),
        )
        .unwrap();

    let denied = test::call_service(&router, test::TestRequest::get().uri("/private"))
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(text(denied).await, "denied");

    let allowed = test::call_service(
        &router,
        test::TestRequest::get()
            .uri("/private")
            .insert_header(("authorization", "token")),
    )
    .await
    .unwrap();
    assert_eq!(text(allowed).await, "secret");
}

#[tokio::test]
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

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/missing"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers().get("x-wrapped").unwrap(), "yes");
}

#[tokio::test]
async fn app_data_is_available_to_middleware() {
    let router = Router::new()
        .app_data(String::from("secret"))
        .middleware(
            |req: HttpRequest, payload: Payload, next: Next| async move {
                if req.app_data::<String>().map(|s| s.as_str()) != Some("secret") {
                    return Ok(HttpResponse::InternalServerError().finish());
                }
                next.call(req, payload).await
            },
        )
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let response = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn middleware_can_be_added_to_a_borrowed_router() {
    // ----- Setup
    let mut router = Router::new().endpoint(named(Method::GET, "/")).unwrap();
    let original = router.clone();

    // ----- Add Middleware
    router.add_middleware(|_, _, _| async { Ok(HttpResponse::Gone().finish()) });

    // ----- Verify Responses
    assert_eq!(answer(&router, Method::GET, "/").await, "410");
    assert_eq!(answer(&original, Method::GET, "/").await, "GET /");
}

// -------------------- Endpoint Middleware --------------------

#[tokio::test]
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

    // ----- Execute request
    let _ = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Execution Order
    assert_eq!(*events.lock().unwrap(), ["before", "handler", "after"]);
}

#[tokio::test]
async fn endpoint_middleware_runs_after_matching() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/items/{id}")
                .method(Method::GET)
                .middleware(
                    |req: HttpRequest, payload: Payload, next: Next| async move {
                        // Path parameters are populated before endpoint middleware.
                        let id = req.param("id").unwrap_or_default();
                        let mut response = next.call(req, payload).await?;
                        response.headers_mut().insert("x-item", id.parse().unwrap());
                        Ok(response)
                    },
                )
                .handler(|| async { "item" }),
        )
        .unwrap();

    let response = test::call_service(&router, test::TestRequest::get().uri("/items/9"))
        .await
        .unwrap();

    assert_eq!(response.headers()["x-item"], "9");
    assert_eq!(text(response).await, "item");
}
