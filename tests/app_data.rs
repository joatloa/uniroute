mod common;

use actix_web::test;
use http::Method;
use uniroute::{Endpoint, Router, extract::Data};

// -------------------- Application Data --------------------

#[actix_web::test]
async fn shared_app_data_is_extracted() {
    // ----- Setup
    let router = Router::new()
        .app_data(String::from("shared"))
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|data: Data<String>| async move { data.to_string() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"shared");
}

// -------------------- Shared Data and Router Cloning --------------------

#[actix_web::test]
async fn shared_app_data_is_available_through_router_clones() {
    // ----- Setup
    let router = Router::new()
        .app_data(42_u32)
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|data: Data<u32>| async move { data.to_string() }),
        )
        .unwrap();

    let clone = router.clone();

    let app_one = init_app!(router);
    let app_two = init_app!(clone);

    // ----- Execute Requests
    let first = test::call_service(&app_one, test::TestRequest::get().uri("/").to_request()).await;

    let second = test::call_service(&app_two, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Responses
    assert_eq!(test::read_body(first).await.as_ref(), b"42");
    assert_eq!(test::read_body(second).await.as_ref(), b"42");
}
