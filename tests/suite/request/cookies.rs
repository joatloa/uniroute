use uniroute::{HttpRequest, test};

use crate::support::inspect;

// -------------------- Helpers --------------------

/// A request with two cookie headers, of which the second has an invalid entry.
fn request() -> test::TestRequest {
    test::TestRequest::get()
        .append_header(("cookie", "name=a%20b; theme=dark"))
        .append_header(("cookie", "invalid; lang=en"))
}

// -------------------- Cookies --------------------

#[tokio::test]
async fn cookies_are_decoded_unless_raw() {
    // ----- Execute Request
    let values = inspect(request(), |request: HttpRequest| {
        format!(
            "{}|{}",
            request.cookie("name").unwrap().value(),
            request.cookie_raw("name").unwrap().value(),
        )
    })
    .await;

    // ----- Verify Values
    assert_eq!(values, "a b|a%20b");
}

#[tokio::test]
async fn cookies_of_every_header_are_listed() {
    // ----- Execute Request
    let names = inspect(request(), |request: HttpRequest| {
        let names = |cookies: Vec<uniroute::Cookie<'static>>| {
            let names: Vec<_> = cookies.iter().map(|c| c.name().to_owned()).collect();
            names.join(",")
        };
        format!(
            "{}|{}",
            names(request.cookies()),
            names(request.cookies_raw())
        )
    })
    .await;

    // ----- Verify Names
    assert_eq!(names, "name,theme,lang|name,theme,lang");
}

#[tokio::test]
async fn missing_and_unreadable_cookies_are_none() {
    // ----- Setup
    let value = http::HeaderValue::from_bytes(b"name=\xff").unwrap();
    let request = test::TestRequest::get().insert_header(("cookie", value));

    // ----- Verify Cookies
    inspect(request, |request| {
        assert!(request.cookie("name").is_none());
        assert!(request.cookie_raw("name").is_none());
        String::new()
    })
    .await;
}
