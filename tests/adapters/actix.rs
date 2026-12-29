#[path = "common.rs"]
mod common;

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

    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(router))
            .default_service(web::to(actix_adapter::handler)),
    )
    .await;

    // ----- Execute Request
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

    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(router))
            .default_service(web::to(actix_adapter::handler)),
    )
    .await;

    // ----- Execute Request
    let response = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/echo")
            .set_json(serde_json::json!({"value": 5}))
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.as_ref(), br#"{"value":5}"#);
}

#[actix_web::test]
async fn actix_adapter_works_over_a_connection() {
    let router = web::Data::new(common::router());
    let server = actix_web::HttpServer::new(move || {
        App::new()
            .app_data(router.clone())
            .default_service(web::to(actix_adapter::handler))
    })
    .workers(1)
    .bind(("127.0.0.1", 0))
    .unwrap();
    let port = server.addrs()[0].port();
    let server = server.run();
    let handle = server.handle();
    actix_web::rt::spawn(server);

    common::check(port, 3_000_000).await;
    handle.stop(false).await;
}
