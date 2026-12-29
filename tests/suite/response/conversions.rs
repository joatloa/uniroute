use std::borrow::Cow;

use bytes::{Bytes, BytesMut};
use http_body::Body;
use http_body_util::BodyExt;
use uniroute::{HttpResponse, StatusCode, ToResponse};

// -------------------- Helpers --------------------

/// The status, content type and body of the converted value.
async fn convert(value: impl ToResponse) -> (u16, String, Bytes) {
    let response = value.to_response();
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .map_or("", |value| value.to_str().unwrap())
        .to_owned();
    let body = response.into_body();
    let length = body.size_hint().exact();
    let is_empty = body.is_end_stream();
    let body = body.collect().await.unwrap().to_bytes();

    // The body knows its length in advance.
    assert_eq!(length, Some(body.len() as u64));
    assert_eq!(is_empty, body.is_empty());

    (status, content_type, body)
}

// -------------------- Text and Bytes --------------------

#[tokio::test]
async fn text_is_sent_as_utf8() {
    let expected = (200, "text/plain; charset=utf-8".to_owned(), "é".into());

    assert_eq!(convert("é").await, expected);
    assert_eq!(convert("é".to_owned()).await, expected);
    assert_eq!(convert(Cow::Borrowed("é")).await, expected);
    assert_eq!(convert(Cow::<str>::Owned("é".into())).await, expected);
}

#[tokio::test]
async fn bytes_are_sent_as_octet_stream() {
    let expected = (200, "application/octet-stream".to_owned(), "raw".into());

    assert_eq!(convert(b"raw".to_vec()).await, expected);
    assert_eq!(convert(&b"raw"[..]).await, expected);
    assert_eq!(convert(Bytes::from_static(b"raw")).await, expected);
    assert_eq!(convert(BytesMut::from("raw")).await, expected);
}

// -------------------- Responses --------------------

#[tokio::test]
async fn responses_and_builders_are_kept() {
    // ----- Setup
    let body = HttpResponse::Ok().body("inner").into_body();
    let foreign = http::Response::builder().status(202).body(body).unwrap();

    // ----- Verify Responses
    assert_eq!(convert(foreign).await, (202, String::new(), "inner".into()));
    assert_eq!(
        convert(HttpResponse::Created()).await,
        (201, String::new(), Bytes::new())
    );
    assert_eq!(
        convert(HttpResponse::Conflict().body("own")).await,
        (409, String::new(), "own".into())
    );
}

// -------------------- Option and Result --------------------

#[test]
fn optional_response_none_becomes_not_found() {
    // ----- Setup
    let response = Option::<String>::None.to_response();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn options_and_results_convert_what_they_contain() {
    // ----- Setup
    let text = "text/plain; charset=utf-8".to_owned();
    let result = |ok: bool| {
        if ok {
            Ok("fine")
        } else {
            Err(HttpResponse::BadRequest())
        }
    };

    // ----- Verify Option
    assert_eq!(
        convert(Some("some")).await,
        (200, text.clone(), "some".into())
    );
    assert_eq!(
        convert(None::<&str>).await,
        (404, String::new(), Bytes::new())
    );

    // ----- Verify Result
    assert_eq!(convert(result(true)).await, (200, text, "fine".into()));
    assert_eq!(
        convert(result(false)).await,
        (400, String::new(), Bytes::new())
    );
}
