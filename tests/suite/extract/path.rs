use std::collections::HashMap;

use serde::Deserialize;
use uniroute::{Endpoint, Method, Router, StatusCode, extract::Path, test};

// -------------------- Types --------------------

#[derive(Deserialize)]
struct Id {
    id: u64,
}

// -------------------- Path --------------------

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
async fn path_values_are_percent_decoded_once() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/{name}").method(Method::GET).handler(
            |mut path: Path<HashMap<String, String>>| async move {
                path.insert("extra".into(), "1".into());
                let path = path.into_inner();
                assert_eq!(path.len(), 2);
                path["name"].clone()
            },
        ))
        .unwrap();

    for (path, expected) in [
        ("/ada%20l", "ada l"),
        ("/a%26b%3Dc", "a&b=c"),
        ("/a+b", "a+b"),
        ("/%2541", "%41"),
    ] {
        // ----- Execute Request
        let request = test::TestRequest::get().uri(path);
        let body = test::call_and_read_body(&router, request).await;

        // ----- Verify Response
        assert_eq!(body.unwrap(), expected, "{path}");
    }
}
