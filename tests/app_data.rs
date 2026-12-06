mod common;

use actix_web::test;
use http::Method;
use std::{cell::RefCell, sync::Arc};
use uniroute::{
    Endpoint, Router,
    extract::{SharedData, WorkerData},
};

// -------------------- Application Data --------------------

#[actix_web::test]
async fn shared_app_data_is_extracted() {
    // ----- Setup
    let router = Router::new()
        .app_data(String::from("shared"))
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|data: SharedData<String>| async move { data.to_string() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"shared");
}

#[actix_web::test]
async fn worker_local_non_send_data_is_extracted() {
    // ----- Setup
    let router =
        Router::new()
            .app_data_factory(|| RefCell::new(17usize))
            .unwrap()
            .endpoint(Endpoint::path("/").method(Method::GET).handler(
                |data: WorkerData<RefCell<usize>>| async move { data.borrow().to_string() },
            ))
            .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"17");
}

#[actix_web::test]
async fn worker_factory_state_is_independent_between_workers() {
    // ----- Setup
    let router = Router::new()
        .app_data_factory(|| RefCell::new(0usize))
        .unwrap()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |data: WorkerData<RefCell<usize>>| async move {
                *data.borrow_mut() += 1;
                data.borrow().to_string()
            },
        ))
        .unwrap();

    let app_one = init_app!(router.clone());
    let app_two = init_app!(router);

    // ----- Execute requests
    let first = test::call_service(&app_one, test::TestRequest::get().uri("/").to_request()).await;
    let second = test::call_service(&app_two, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Responses
    assert_eq!(test::read_body(first).await.as_ref(), b"1");
    assert_eq!(test::read_body(second).await.as_ref(), b"1");
}

// -------------------- Shared Data and Router Cloning --------------------

#[test]
async fn shared_data_is_reused_by_router_clones() {
    // ----- Setup
    let value = Arc::new(42_u32);
    let router = Router::new().app_data(value.as_ref().to_owned());
    let clone = router.clone();

    // ----- Verify Shared Data
    assert_eq!(*router.get_app_data::<u32>().unwrap(), 42);
    assert_eq!(*clone.get_app_data::<u32>().unwrap(), 42);
}
