use uniroute::{Endpoint, HeaderMap, Method, Router, extract::Headers, test};

// -------------------- Headers --------------------

#[tokio::test]
async fn extracts_headers() {
    // ----- Setup
    let router =
        Router::new()
            .endpoint(Endpoint::path("/").method(Method::GET).handler(
                |headers: Headers| async move {
                    headers
                        .get("x-test")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("missing")
                        .to_owned()
                },
            ))
            .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(
        &router,
        test::TestRequest::get()
            .uri("/")
            .insert_header(("x-test", "present")),
    )
    .await
    .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"present");
}

#[tokio::test]
async fn headers_convert_to_a_header_map() {
    // ----- Setup
    let router =
        Router::new()
            .endpoint(Endpoint::path("/").method(Method::GET).handler(
                |headers: Headers| async move {
                    let borrowed: &HeaderMap = headers.as_ref();
                    let borrowed = borrowed.clone();
                    let owned = headers.into_inner();
                    assert_eq!(borrowed, owned);
                    owned.get_all("x-tag").iter().count().to_string()
                },
            ))
            .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::get()
        .append_header(("x-tag", "a"))
        .append_header(("x-tag", "b"));
    let body = test::call_and_read_body(&router, request).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "2");
}
