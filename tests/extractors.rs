use serde::Deserialize;
use uniroute::{
    Endpoint, Method, Router, StatusCode,
    extract::{Extension, Headers, Json, Path, Query},
    test,
};

// -------------------- Types --------------------

#[derive(Deserialize)]
struct Id {
    id: u64,
}

#[derive(Deserialize)]
struct Paging {
    page: u32,
}

#[derive(Deserialize)]
struct Input {
    name: String,
}

// -------------------- Request Extraction --------------------

#[tokio::test]
async fn extracts_path_parameters() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users/{id}")
                .method(Method::GET)
                .handler(|path: Path<Id>| async move { path.id.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/users/73"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"73");
}

#[tokio::test]
async fn invalid_path_parameter_is_handled_as_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
        .endpoint(
            Endpoint::path("/users/{id}")
                .method(Method::GET)
                .handler(|path: Path<Id>| async move { path.id.to_string() }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/users/nope"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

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

// -------------------- Request Extensions --------------------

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
async fn missing_extension_is_an_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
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
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

// -------------------- Optional and Result Extractors --------------------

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
