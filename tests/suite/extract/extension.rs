use uniroute::{Endpoint, Method, Router, StatusCode, extract::Extension, test};

// -------------------- Extension --------------------

#[tokio::test]
async fn extracts_request_extension_inserted_by_middleware() {
    // ----- Setup
    let router = Router::new()
        .middleware(|request, payload, next| async move {
            request
                .extensions_mut()
                .insert(String::from("from-middleware"));

            next.call(request, payload).await
        })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|value: Extension<String>| async move { value.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"from-middleware");
}

#[tokio::test]
async fn missing_extension_is_an_internal_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|error, _| async move { uniroute::HttpResponse::build(error.status()).finish() })
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|value: Extension<String>| async move { value.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn changing_an_extracted_extension_leaves_the_request_alone() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |mut value: Extension<String>, request: uniroute::HttpRequest| async move {
                value.push('!');
                let original = request.extension::<String>().unwrap();
                format!("{} {original}", value.into_inner())
            },
        ))
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::get().extension("hi".to_owned());
    let body = test::call_and_read_body(&router, request).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "hi! hi");
}
