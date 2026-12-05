mod common;

use actix_web::{http::StatusCode, test};
use http::Method;
use serde::Deserialize;
use uniroute::{Endpoint, Extension, Headers, JsonBody, PathParams, QueryParams, Router};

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

#[actix_web::test]
async fn extracts_path_parameters() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users/{id}")
                .method(Method::GET)
                .handler(|path: PathParams<Id>| async move { path.id.to_string() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/users/73").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"73");
}

#[actix_web::test]
async fn invalid_path_parameter_is_handled_as_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
        .endpoint(
            Endpoint::path("/users/{id}")
                .method(Method::GET)
                .handler(|path: PathParams<Id>| async move { path.id.to_string() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get().uri("/users/nope").to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[actix_web::test]
async fn extracts_query_parameters() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/search")
                .method(Method::GET)
                .handler(|query: QueryParams<Paging>| async move { query.page.to_string() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get().uri("/search?page=4").to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"4");
}

#[actix_web::test]
async fn invalid_query_is_an_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
        .endpoint(
            Endpoint::path("/search")
                .method(Method::GET)
                .handler(|query: QueryParams<Paging>| async move { query.page.to_string() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/search?page=bad")
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[actix_web::test]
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

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/")
            .insert_header(("x-test", "present"))
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"present");
}

#[actix_web::test]
async fn extracts_json_body() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::POST)
                .handler(|body: JsonBody<Input>| async move { body.name.clone() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/")
            .set_json(serde_json::json!({"name":"Ada"}))
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"Ada");
}

#[actix_web::test]
async fn malformed_json_is_an_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_, _| async { uniroute::HttpResponse::BadRequest().finish() })
        .endpoint(
            Endpoint::path("/")
                .method(Method::POST)
                .handler(|body: JsonBody<Input>| async move { body.name.clone() }),
        )
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/")
            .insert_header(("content-type", "application/json"))
            .set_payload("{")
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

// -------------------- Request Extensions --------------------

#[actix_web::test]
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

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"from-middleware");
}

#[actix_web::test]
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

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(&app, test::TestRequest::get().uri("/").to_request()).await;

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

// -------------------- Optional and Result Extractors --------------------

#[actix_web::test]
async fn option_extractor_swallows_inner_extraction_failure() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/optional").method(Method::GET).handler(
            |query: Option<QueryParams<Paging>>| async move {
                query
                    .map(|value| value.page.to_string())
                    .unwrap_or_else(|| "none".into())
            },
        ))
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response =
        test::call_service(&app, test::TestRequest::get().uri("/optional").to_request()).await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"none");
}

#[actix_web::test]
async fn result_extractor_preserves_inner_extraction_error() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/result").method(Method::GET).handler(
            |query: Result<QueryParams<Paging>, uniroute::UnirouteError>| async move {
                if query.is_err() { "error" } else { "ok" }
            },
        ))
        .unwrap();

    let app = init_app!(router);

    // ----- Execute request
    let response = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/result?page=bad")
            .to_request(),
    )
    .await;

    // ----- Verify Response
    assert_eq!(test::read_body(response).await.as_ref(), b"error");
}
