use http::{HeaderValue, StatusCode, header::CONTENT_TYPE};
use uniroute::{Cookie, HttpResponse, ToResponse};

// -------------------- Response Construction --------------------

#[test]
fn response_builder_sets_status_and_headers() {
    // ----- Setup
    let response = HttpResponse::build(StatusCode::CREATED)
        .insert_header(CONTENT_TYPE, HeaderValue::from_static("text/plain"))
        .body("created");

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.headers().get(CONTENT_TYPE).unwrap(), "text/plain");
}

#[test]
fn response_builder_can_finish_empty_response() {
    // ----- Setup
    let response = HttpResponse::NoContent().finish();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[test]
fn response_can_be_converted_from_string() {
    // ----- Setup
    let response = String::from("hello").to_response();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn response_can_be_converted_from_bytes() {
    // ----- Setup
    let response = bytes::Bytes::from_static(b"bytes").to_response();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn cookie_builder_accepts_cookie() {
    // ----- Setup
    let cookie = Cookie::new("session", "abc");
    let response = HttpResponse::Ok().cookie(cookie).unwrap().finish();

    // ----- Verify Response
    assert!(response.headers().contains_key(http::header::SET_COOKIE));
}

#[test]
fn optional_response_none_becomes_not_found() {
    // ----- Setup
    let response = Option::<String>::None.to_response();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
