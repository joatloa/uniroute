use serde::Deserialize;
use uniroute::{Endpoint, Method, Router, extract::Query, test};

// -------------------- Types --------------------

#[derive(Deserialize)]
struct Paging {
    page: u32,
}

// -------------------- Option --------------------

#[tokio::test]
async fn option_extractor_swallows_inner_extraction_failure() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/optional").method(Method::GET).handler(
            |query: Option<Query<Paging>>| async move {
                query
                    .map(|value| value.page.to_string())
                    .unwrap_or_else(|| "none".into())
            },
        ))
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/optional"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"none");
}

// -------------------- Result --------------------

#[tokio::test]
async fn result_extractor_preserves_inner_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/result").method(Method::GET).handler(
            |query: Result<Query<Paging>, uniroute::UnirouteError>| async move {
                if query.is_err() { "error" } else { "ok" }
            },
        ))
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/result?page=bad"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"error");
}
