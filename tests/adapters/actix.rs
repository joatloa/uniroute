use actix_web::{App, http::StatusCode, test, web};
use http::Method;
use uniroute::{Endpoint, Router, adapters::actix_adapter, extract::Json};

// -------------------- Actix Adapter --------------------

#[actix_web::test]
async fn actix_adapter_translates_request_and_response() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/adapter")
                .method(Method::GET)
                .handler(|| async { "adapter works" }),
        )
        .unwrap();

    let worker = web::Data::new(router.worker());

    let app = test::init_service(
        App::new()
            .app_data(worker)
            .default_service(web::to(actix_adapter::handler)),
    )
    .await;

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/adapter").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.as_ref(), b"adapter works");
}

#[actix_web::test]
async fn actix_adapter_preserves_request_payload() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/echo")
                .method(Method::POST)
                .handler(|body: Json<serde_json::Value>| async move { body.to_string() }),
        )
        .unwrap();

    let worker = web::Data::new(router.worker());

    let app = test::init_service(
        App::new()
            .app_data(worker)
            .default_service(web::to(actix_adapter::handler)),
    )
    .await;

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/echo")
            .set_json(serde_json::json!({"value":5}))
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.as_ref(), b"{\"value\":5}");
}
