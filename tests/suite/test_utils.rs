use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uniroute::{
    Endpoint, HttpRequest, Method, OnRequest, Router, StatusCode, UnirouteError,
    extract::{Extension, Json},
    test,
};

// -------------------- Types --------------------

#[derive(Debug, Clone, PartialEq)]
struct CurrentUser(String);

#[derive(Debug, Serialize, Deserialize)]
struct NewUser {
    name: String,
}

// -------------------- Requests --------------------

#[tokio::test]
async fn set_json_sets_content_type_and_headers_are_applied() {
    let router = Router::new()
        .endpoint(Endpoint::path("/echo").method(Method::POST).handler(
            |request: HttpRequest| async move {
                let tags: Vec<_> = request
                    .headers()
                    .get_all("x-tag")
                    .iter()
                    .map(|value| value.to_str().unwrap().to_owned())
                    .collect();

                format!(
                    "{}|{}|{}",
                    request.content_type().unwrap_or_default(),
                    request.headers()["x-single"].to_str().unwrap(),
                    tags.join(",")
                )
            },
        ))
        .unwrap();

    let request = test::TestRequest::post()
        .uri("/echo")
        .insert_header(("x-single", "first"))
        .insert_header(("x-single", "second"))
        .append_header(("x-tag", "a"))
        .append_header(("x-tag", "b"))
        .set_json(NewUser {
            name: "x".to_owned(),
        });

    let body = test::call_and_read_body(&router, request).await.unwrap();

    assert_eq!(
        String::from_utf8(body.to_vec()).unwrap(),
        "application/json|second|a,b"
    );
}

#[tokio::test]
async fn raw_payload_is_available_to_handlers() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/raw")
                .method(Method::POST)
                .handler(|user: Json<NewUser>| async move { user.name.to_uppercase() }),
        )
        .unwrap();

    let request = test::TestRequest::post()
        .uri("/raw")
        .set_payload(r#"{"name":"bob"}"#);
    let body = test::call_and_read_body(&router, request).await.unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "BOB");
}

#[tokio::test]
async fn request_extensions_are_available_to_handlers() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/me")
                .method(Method::GET)
                .handler(|user: Extension<CurrentUser>| async move { user.0.0.clone() }),
        )
        .unwrap();

    let request = test::TestRequest::get()
        .uri("/me")
        .extension(CurrentUser("grace".to_owned()));

    let body = test::call_and_read_body(&router, request).await.unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "grace");
}

// -------------------- Invalid Requests --------------------

#[tokio::test]
async fn invalid_builder_input_is_reported() {
    // ----- Setup
    let router = Router::new();
    let get = test::TestRequest::get;

    for request in [
        get().insert_header(("bad header name", "v")),
        get().append_header(("x-test", "bad\nvalue")),
        get().uri("not a uri"),
        // The first error is kept.
        get()
            .uri("not a uri")
            .set_json(HashMap::from([((1, 2), 3)])),
    ] {
        // ----- Verify Error
        let result = test::call_service(&router, request).await;
        assert!(matches!(result, Err(UnirouteError::Internal(_))));
    }

    // ----- Unserializable JSON
    let request = get().set_json(HashMap::from([((1, 2), 3)]));
    let result = test::call_and_read_body(&router, request).await;
    assert!(matches!(result, Err(UnirouteError::Serialization(_))));
}

// -------------------- Responses --------------------

#[tokio::test]
async fn a_body_that_is_not_json_is_reported() {
    // ----- Setup
    let router = Router::new().on_request(|_, _| async { OnRequest::response("text") });

    // ----- Execute Request
    let result = test::call_and_read_body_json(&router, test::TestRequest::get()).await;

    // ----- Verify Error
    assert!(matches!(result, Err(UnirouteError::Deserialization(_))));
}

#[tokio::test]
async fn unmatched_requests_are_answered_by_the_router() {
    // ----- Execute Request
    let response = test::call_service(&Router::new(), test::TestRequest::get())
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
