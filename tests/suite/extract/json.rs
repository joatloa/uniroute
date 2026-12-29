use serde::Deserialize;
use uniroute::{Endpoint, Method, Router, StatusCode, extract::Json, test};

// -------------------- Types --------------------

#[derive(Deserialize)]
struct Input {
    name: String,
}

// -------------------- Json --------------------

#[tokio::test]
async fn extracts_json_body() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::POST)
                .handler(|body: Json<Input>| async move { body.name.clone() }),
        )
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(
        &router,
        test::TestRequest::post()
            .uri("/")
            .set_json(serde_json::json!({"name":"Ada"})),
    )
    .await
    .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"Ada");
}

#[tokio::test]
async fn malformed_json_is_an_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
        .endpoint(
            Endpoint::path("/")
                .method(Method::POST)
                .handler(|body: Json<Input>| async move { body.name.clone() }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(
        &router,
        test::TestRequest::post()
            .uri("/")
            .insert_header(("content-type", "application/json"))
            .set_payload("{"),
    )
    .await
    .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn json_can_be_changed_and_unwrapped() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::POST).handler(
            |mut body: Json<Vec<u32>>| async move {
                body.push(3);
                format!("{:?}", body.into_inner())
            },
        ))
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::post().set_json([1, 2]);
    let body = test::call_and_read_body(&router, request).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "[1, 2, 3]");
}

#[tokio::test]
async fn only_the_first_extractor_gets_the_body() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::POST).handler(
            |first: Json<u32>, second: Option<Json<u32>>| async move {
                format!("{} {}", *first, second.is_some())
            },
        ))
        .unwrap();

    // ----- Execute Request
    let request = test::TestRequest::post().set_json(1);
    let body = test::call_and_read_body(&router, request).await;

    // ----- Verify Response
    assert_eq!(body.unwrap(), "1 false");
}
