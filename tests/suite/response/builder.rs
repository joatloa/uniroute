use std::collections::HashMap;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, HeaderValue, SET_COOKIE};
use http_body_util::{BodyExt, Full};
use uniroute::{
    Cookie, HttpResponse, StatusCode, UnirouteError, Version, response::HttpResponseBuilder,
};

use crate::support::text;

// -------------------- Head --------------------

#[test]
fn response_builder_sets_status_and_headers() {
    // ----- Setup
    let response = HttpResponse::build(StatusCode::CREATED)
        .content_type("text/plain")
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
fn headers_are_replaced_appended_and_removed() {
    // ----- Setup
    let response = HttpResponse::Ok()
        .status(StatusCode::ACCEPTED)
        .version(Version::HTTP_2)
        .insert_header(("x-one", "first"))
        .insert_header(("x-one", "second"))
        .append_header(("x-many", "a"))
        .append_header(("x-many", "b"))
        .insert_header(("x-gone", "1"))
        .remove_header("x-gone".parse().unwrap())
        .finish();

    // ----- Verify Response
    let headers = response.headers();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(response.version(), Version::HTTP_2);
    assert_eq!(headers.get_all("x-one").iter().count(), 1);
    assert_eq!(headers["x-one"], "second");
    assert_eq!(headers.get_all("x-many").iter().count(), 2);
    assert!(!headers.contains_key("x-gone"));
}

#[test]
fn cookies_are_appended() {
    // ----- Setup
    let response = HttpResponse::Ok()
        .cookie(Cookie::new("a", "1"))
        .cookie(Cookie::build(("b", "2")).http_only(true))
        .finish();

    // ----- Verify Response
    let cookies: Vec<_> = response.headers().get_all(SET_COOKIE).iter().collect();
    assert_eq!(cookies, ["a=1", "b=2; HttpOnly"]);
}

#[test]
fn extensions_reach_the_response() {
    // ----- Setup
    let mut builder = HttpResponse::Ok();
    builder.extensions_mut().unwrap().insert(5_u32);

    // ----- Verify Extensions
    assert_eq!(builder.extensions().unwrap().get::<u32>(), Some(&5));
    assert_eq!(builder.finish().extensions().get::<u32>(), Some(&5));
    assert!(builder.extensions().is_none());
}

// -------------------- Body --------------------

#[tokio::test]
async fn json_sets_the_content_type_unless_there_is_one() {
    for (content_type, expected) in [
        (None, "application/json"),
        (Some("application/problem+json"), "application/problem+json"),
    ] {
        // ----- Setup
        let mut builder = HttpResponse::Ok();
        if let Some(content_type) = content_type {
            builder.content_type(content_type);
        }
        let response = builder.json([1, 2]);

        // ----- Verify Response
        assert_eq!(response.headers()[CONTENT_TYPE], expected);
        assert_eq!(text(response).await, "[1,2]");
    }
}

#[tokio::test]
async fn typed_bodies_are_kept() {
    // ----- Setup
    let body = || Full::new(Bytes::from_static(b"typed")).map_err(UnirouteError::from);

    // ----- Verify Responses
    for response in [
        HttpResponse::Ok().message_body(body()),
        HttpResponse::Ok().streaming(body()),
    ] {
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body, "typed");
    }
}

// -------------------- Errors --------------------

#[tokio::test]
async fn unserializable_json_is_an_error() {
    // ----- Setup
    let response = HttpResponse::Ok().json(HashMap::from([((1, 2), 3)]));

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(matches!(
        response.error(),
        Some(UnirouteError::Serialization(_))
    ));
    assert_eq!(text(response).await, "");
}

#[test]
fn invalid_input_is_an_error() {
    // ----- Setup
    let builds: [fn(&mut HttpResponseBuilder) -> &mut HttpResponseBuilder; 4] = [
        |builder| builder.insert_header(("bad name", "v")),
        |builder| builder.append_header(("x-test", "bad\nvalue")),
        |builder| builder.content_type("bad\nvalue"),
        |builder| builder.cookie(Cookie::new("a", "bad\nvalue")),
    ];

    for build in builds {
        // ----- Build Response
        let response = build(&mut HttpResponse::Ok()).finish();

        // ----- Verify Response
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(matches!(response.error(), Some(UnirouteError::Internal(_))));
    }
}

#[test]
fn the_first_error_is_kept_and_later_changes_are_ignored() {
    // ----- Setup
    let mut builder = HttpResponse::Ok();
    builder
        .insert_header(("bad name", "v"))
        .insert_header(("x-test", "bad\nvalue"))
        .status(StatusCode::ACCEPTED)
        .version(Version::HTTP_2)
        .insert_header(("x-late", "1"))
        .append_header(("x-late", "2"))
        .remove_header(CONTENT_TYPE);
    assert!(builder.extensions().is_none());
    assert!(builder.extensions_mut().is_none());

    // ----- Build Response
    let response = builder.json("ignored");

    // ----- Verify Response
    let error = response.error().unwrap();
    assert_eq!(
        error.to_string(),
        "internal error: invalid HTTP header name"
    );
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(response.version(), Version::HTTP_11);
    assert!(response.headers().is_empty());
}

// -------------------- Reuse --------------------

#[test]
fn take_leaves_a_fresh_builder() {
    // ----- Setup
    let mut builder = HttpResponse::Created();
    builder.insert_header(("x-test", HeaderValue::from_static("1")));

    // ----- Take Builder
    let first = builder.take().finish();
    let second = builder.finish();

    // ----- Verify Responses
    assert_eq!(first.status(), StatusCode::CREATED);
    assert_eq!(first.headers()["x-test"], "1");
    assert_eq!(second.status(), StatusCode::OK);
    assert!(second.headers().is_empty());
}

#[test]
#[should_panic(expected = "response builder has already been finalized")]
fn finishing_twice_panics() {
    let mut builder = HttpResponse::Ok();
    builder.finish();
    builder.finish();
}

// -------------------- Status Shortcuts --------------------

#[test]
fn shortcuts_use_the_matching_status() {
    macro_rules! check {
        ($($shortcut:ident $code:literal)*) => {
            $(
                let status = HttpResponse::$shortcut().finish().status();
                assert_eq!(status.as_u16(), $code, stringify!($shortcut));
            )*
        };
    }

    // ----- Informational
    check!(Continue 100 SwitchingProtocols 101 Processing 102 EarlyHints 103);

    // ----- Success
    check!(
        Ok 200 Created 201 Accepted 202 NonAuthoritativeInformation 203 NoContent 204
        ResetContent 205 PartialContent 206 MultiStatus 207 AlreadyReported 208 ImUsed 226
    );

    // ----- Redirection
    check!(
        MultipleChoices 300 MovedPermanently 301 Found 302 SeeOther 303 NotModified 304
        UseProxy 305 TemporaryRedirect 307 PermanentRedirect 308
    );

    // ----- Client errors
    check!(
        BadRequest 400 Unauthorized 401 PaymentRequired 402 Forbidden 403 NotFound 404
        MethodNotAllowed 405 NotAcceptable 406 ProxyAuthenticationRequired 407
        RequestTimeout 408 Conflict 409 Gone 410 LengthRequired 411 PreconditionFailed 412
        PayloadTooLarge 413 UriTooLong 414 UnsupportedMediaType 415 RangeNotSatisfiable 416
        ExpectationFailed 417 ImATeapot 418 MisdirectedRequest 421 UnprocessableEntity 422
        Locked 423 FailedDependency 424 TooEarly 425 UpgradeRequired 426
        PreconditionRequired 428 TooManyRequests 429 RequestHeaderFieldsTooLarge 431
        UnavailableForLegalReasons 451
    );

    // ----- Server errors
    check!(
        InternalServerError 500 NotImplemented 501 BadGateway 502 ServiceUnavailable 503
        GatewayTimeout 504 HttpVersionNotSupported 505 VariantAlsoNegotiates 506
        InsufficientStorage 507 LoopDetected 508 NotExtended 510
        NetworkAuthenticationRequired 511
    );
}
