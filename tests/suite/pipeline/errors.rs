use std::{fmt, io};

use serde::Deserialize;
use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, Router, StatusCode, UnirouteError, extract::Json,
    test,
};

use crate::support::text;

// -------------------- Types --------------------

#[derive(Deserialize)]
#[allow(dead_code)]
struct NewUser {
    name: String,
}

// -------------------- Without a Handler --------------------

#[tokio::test]
async fn extractor_failure_is_returned_without_error_handler() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|_user: Json<NewUser>| async { "ok" }),
        )
        .unwrap();

    let result = test::call_service(
        &router,
        test::TestRequest::post()
            .uri("/users")
            .set_payload("not json"),
    )
    .await;

    assert!(matches!(result, Err(UnirouteError::Extractor(_))));
}

// -------------------- With a Handler --------------------

#[tokio::test]
async fn on_error_converts_handler_error_to_response() {
    // ----- Setup
    let router = Router::new()
        .on_error(|_error, _request| async { HttpResponse::InternalServerError().body("handled") })
        .middleware(|_request, _payload, _next| async {
            Err(uniroute::UnirouteError::User(Box::new(
                std::io::Error::other("failure"),
            )))
        });

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        test::read_body(response).await.unwrap().as_ref(),
        b"handled"
    );
}

#[tokio::test]
async fn error_handler_converts_extractor_failure_to_response() {
    let router = Router::new()
        .on_error(|_error: UnirouteError, _req: HttpRequest| async move {
            HttpResponse::BadRequest().body("bad request")
        })
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|_user: Json<NewUser>| async { "ok" }),
        )
        .unwrap();

    let response = test::call_service(
        &router,
        test::TestRequest::post().uri("/users").set_payload("nope"),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(text(response).await, "bad request");
}

// -------------------- Error Type --------------------

#[test]
fn errors_name_their_kind_and_expose_the_cause() {
    // ----- Setup
    let cause = || Box::new(io::Error::other("cause"));
    let http = http::Request::builder()
        .uri("not a uri")
        .body(())
        .unwrap_err();

    for (error, expected) in [
        (UnirouteError::Body(cause()), "body error: cause"),
        (
            UnirouteError::Serialization(cause()),
            "serialization error: cause",
        ),
        (
            UnirouteError::Deserialization(cause()),
            "deserialization error: cause",
        ),
        (UnirouteError::User(cause()), "user error: cause"),
        (UnirouteError::Handler(cause()), "handler error: cause"),
        (UnirouteError::Extractor(cause()), "extractor error: cause"),
        (UnirouteError::Internal(cause()), "internal error: cause"),
    ] {
        // ----- Verify Error
        assert_eq!(error.to_string(), expected);
        assert!(error.downcast_ref::<io::Error>().is_some());
        assert!(error.downcast_ref::<fmt::Error>().is_none());
    }

    // ----- HTTP Errors
    let error = UnirouteError::from(http);
    assert!(error.to_string().starts_with("HTTP error: "));
    assert!(error.downcast_ref::<http::Error>().is_some());
}
