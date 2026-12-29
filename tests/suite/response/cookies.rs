use http::header::SET_COOKIE;
use uniroute::{Cookie, CookieDuration, HttpResponse, SameSite};

// -------------------- Helpers --------------------

fn names(response: &HttpResponse) -> Vec<String> {
    response
        .cookies()
        .map(|cookie| cookie.name().to_owned())
        .collect()
}

// -------------------- Cookies --------------------

#[test]
fn cookies_are_added_and_deleted() {
    // ----- Setup
    let mut response = HttpResponse::Ok().finish();
    for (name, value) in [("a", "1"), ("b", "2"), ("a", "3")] {
        response.add_cookie(&Cookie::new(name, value)).unwrap();
    }
    assert_eq!(names(&response), ["a", "b", "a"]);

    // ----- Delete Cookies
    assert_eq!(response.del_cookie("a"), 2);
    assert_eq!(response.del_cookie("a"), 0);

    // ----- Verify Cookies
    assert_eq!(names(&response), ["b"]);
}

#[test]
fn removal_cookies_expire_immediately() {
    // ----- Setup
    let mut response = HttpResponse::Ok().finish();
    let cookie = Cookie::build(("session", "secret")).path("/app").build();

    // ----- Remove Cookie
    response.add_removal_cookie(&cookie).unwrap();

    // ----- Verify Cookie
    let removal = response.cookies().next().unwrap();
    assert_eq!(removal.value(), "");
    assert_eq!(removal.path(), Some("/app"));
    assert_eq!(removal.max_age(), Some(CookieDuration::ZERO));
}

#[test]
fn attributes_survive_parsing() {
    // ----- Setup
    let cookie = Cookie::build(("id", "1"))
        .same_site(SameSite::Strict)
        .secure(true)
        .http_only(true)
        .build();
    let response = HttpResponse::Ok().cookie(cookie.clone()).finish();

    // ----- Verify Cookie
    assert_eq!(response.cookies().next(), Some(cookie));
}

#[test]
fn invalid_cookies_are_rejected_or_skipped() {
    // ----- Setup
    let mut response = HttpResponse::Ok().finish();
    let unreadable = http::HeaderValue::from_bytes(b"a=\xff").unwrap();
    response.headers_mut().append(SET_COOKIE, unreadable);

    // ----- Verify Cookies
    assert!(
        response
            .add_cookie(&Cookie::new("a", "bad\nvalue"))
            .is_err()
    );
    assert!(names(&response).is_empty());

    // Headers that cannot be read are kept.
    assert_eq!(response.del_cookie("a"), 0);
    assert!(response.headers().contains_key(SET_COOKIE));
}
