use std::sync::Arc;

use uniroute::{Endpoint, Method, Router, UnirouteError, extract::Data, test};

// -------------------- Data --------------------

#[tokio::test]
async fn router_app_data_is_available_to_handlers() {
    let router = Router::new()
        .app_data(String::from("database"))
        .app_data(7_u32)
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|db: Data<String>, n: Data<u32>| async move { format!("{}-{}", *db, *n) }),
        )
        .unwrap();

    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "database-7");
}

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

#[tokio::test]
async fn data_shares_the_registered_value() {
    // ----- Setup
    let router = Router::new()
        .app_data(7_u32)
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |data: Data<u32>, request: uniroute::HttpRequest| async move {
                let shared = request.app_data_arc::<u32>().unwrap();
                Arc::ptr_eq(&data.into_inner(), &shared).to_string()
            },
        ))
        .unwrap();

    // ----- Execute Request
    let body = test::call_and_read_body(&router, test::TestRequest::get()).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "true");
}

#[tokio::test]
async fn missing_data_is_an_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|_: Data<u32>| async { "unreachable" }),
        )
        .unwrap();

    // ----- Execute Request
    let error = test::call_service(&router, test::TestRequest::get())
        .await
        .err()
        .unwrap();

    // ----- Verify Error
    assert!(matches!(error, UnirouteError::Extractor(_)));
    assert_eq!(
        error.to_string(),
        "extractor error: Application data not found"
    );
}
