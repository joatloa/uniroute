use serde::Deserialize;
use uniroute::{Endpoint, Method, Router, StatusCode, extract::Query, test};

// -------------------- Types --------------------

#[derive(Deserialize)]
struct Paging {
    page: u32,
}

#[derive(Deserialize)]
struct Search {
    q: String,
    page: u32,
}

// -------------------- Query --------------------

#[tokio::test]
async fn extracts_query_parameters() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/search")
                .method(Method::GET)
                .handler(|query: Query<Paging>| async move { query.page.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/search?page=4"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"4");
}

#[tokio::test]
async fn invalid_query_is_an_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
        .endpoint(
            Endpoint::path("/search")
                .method(Method::GET)
                .handler(|query: Query<Paging>| async move { query.page.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/search?page=bad"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn query_values_are_decoded() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |mut search: Query<Search>| async move {
                search.page += 1;
                let search = search.into_inner();
                format!("{}:{}", search.q, search.page)
            },
        ))
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::get().uri("/?q=a%26b+c&page=2");
    let body = test::call_and_read_body(&router, request).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "a&b c:3");
}
