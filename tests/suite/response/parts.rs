use std::io;

use http::Response;
use uniroute::{HttpResponse, StatusCode, UnirouteError, Version};

use crate::support::text;

// -------------------- Helpers --------------------

fn failure() -> UnirouteError {
    UnirouteError::User(Box::new(io::Error::other("failure")))
}

// -------------------- Construction --------------------

#[tokio::test]
async fn new_responses_are_empty() {
    // ----- Setup
    let response = HttpResponse::new(StatusCode::ACCEPTED);

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert!(response.error().is_none());
    assert_eq!(text(response).await, "");
}

#[test]
fn errors_are_attached_to_the_response() {
    // ----- Setup
    let from_error = HttpResponse::from_error(failure());
    let with_error = HttpResponse::from_response_with_error(Response::new("body"), failure());

    // ----- Verify Responses
    assert_eq!(from_error.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        from_error.error().unwrap().to_string(),
        "user error: failure"
    );
    assert_eq!(with_error.status(), StatusCode::OK);
    assert!(with_error.error().is_some());
}

// -------------------- Head --------------------

#[test]
fn the_head_can_be_changed() {
    // ----- Setup
    let mut response = HttpResponse::from(Response::new(()));

    // ----- Change Head
    *response.status_mut() = StatusCode::GONE;
    *response.version_mut() = Version::HTTP_2;
    response
        .headers_mut()
        .insert("x-test", "1".parse().unwrap());
    response.extensions_mut().insert(5_u32);

    // ----- Verify Response
    let response: Response<()> = response.into();
    assert_eq!(response.status(), StatusCode::GONE);
    assert_eq!(response.version(), Version::HTTP_2);
    assert_eq!(response.headers()["x-test"], "1");
    assert_eq!(response.extensions().get::<u32>(), Some(&5));
}

// -------------------- Body --------------------

#[test]
fn replacing_the_body_keeps_the_rest() {
    // ----- Setup
    let response = || {
        let mut response = HttpResponse::from_response_with_error(Response::new(1), failure());
        *response.status_mut() = StatusCode::GONE;
        response
    };

    // ----- Set Body
    let mut changed = response().set_body("text");
    *changed.body_mut() = "changed";
    assert_eq!(*changed.body(), "changed");
    assert_eq!(changed.status(), StatusCode::GONE);
    assert!(changed.error().is_some());

    // ----- Map Body
    let mapped = response().map_body(|parts, body| {
        parts.status = StatusCode::CREATED;
        body + 1
    });
    assert_eq!(mapped.status(), StatusCode::CREATED);
    assert!(mapped.error().is_some());
    assert_eq!(mapped.into_body(), 2);

    // ----- Drop Body
    let dropped = response().drop_body();
    assert_eq!(dropped.status(), StatusCode::GONE);
    assert!(dropped.error().is_some());
}

// -------------------- Parts --------------------

#[test]
fn responses_split_into_parts() {
    // ----- Setup
    let response = || HttpResponse::from_response_with_error(Response::new("body"), failure());

    // ----- Uniroute parts
    let (head, body) = response().into_parts();
    assert!(head.error().is_some());
    assert_eq!(body, "body");

    // ----- HTTP parts
    let (parts, body) = response().into_http_parts();
    assert_eq!(parts.status, StatusCode::OK);
    assert_eq!(body, "body");

    // ----- HTTP response
    let mut response = response();
    *response.as_http_response_mut().status_mut() = StatusCode::GONE;
    assert_eq!(response.as_http_response().status(), StatusCode::GONE);
    assert_eq!(response.into_inner().into_body(), "body");
}
