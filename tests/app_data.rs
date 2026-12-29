use uniroute::{Endpoint, Method, Router, extract::Data, test};

// -------------------- Application Data --------------------

#[tokio::test]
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

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"shared");
}

// -------------------- Shared Data and Router Cloning --------------------

#[tokio::test]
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

    // ----- Execute Requests
    let first = test::call_and_read_body(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    let second = test::call_and_read_body(&clone, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Responses
    assert_eq!(first.as_ref(), b"42");
    assert_eq!(second.as_ref(), b"42");
}
