use http::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Next, Payload, Router, UnirouteError,
    extract::{Data, Extension, Json, Path, Query},
    test::{self, TestRequest, call_service},
};

// -------------------- Helpers --------------------

async fn body_string(response: HttpResponse) -> String {
    let body = test::read_body(response).await.unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

#[derive(Debug, Clone, PartialEq)]
struct CurrentUser(String);

#[derive(Debug, Serialize, Deserialize)]
struct NewUser {
    name: String,
}

#[derive(Debug, Deserialize)]
struct UserPath {
    id: u32,
}

#[derive(Debug, Deserialize)]
struct Search {
    q: String,
    page: u32,
}

// -------------------- Basic requests --------------------

#[tokio::test]
async fn basic_get_request() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "hello" }),
        )
        .unwrap();

    let response = call_service(&router, TestRequest::get().uri("/"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_string(response).await, "hello");
}

#[tokio::test]
async fn unmatched_path_and_method_use_router_dispatch() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/only-get")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let missing = call_service(&router, TestRequest::get().uri("/missing"))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let wrong_method = call_service(&router, TestRequest::delete().uri("/only-get"))
        .await
        .unwrap();
    assert_eq!(wrong_method.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(wrong_method.headers()["allow"], "GET, HEAD");
}

#[tokio::test]
async fn put_patch_delete_and_custom_methods() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::PUT)
                .handler(|| async { "put" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::PATCH)
                .handler(|| async { "patch" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::DELETE)
                .handler(|| async { "delete" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/r")
                .method(Method::OPTIONS)
                .handler(|| async { "options" }),
        )
        .unwrap();

    for (request, expected) in [
        (TestRequest::put(), "put"),
        (TestRequest::patch(), "patch"),
        (TestRequest::delete(), "delete"),
        (TestRequest::get().method(Method::OPTIONS), "options"),
    ] {
        let response = call_service(&router, request.uri("/r")).await.unwrap();
        assert_eq!(body_string(response).await, expected);
    }
}

// -------------------- Payloads --------------------

#[tokio::test]
async fn post_with_json_payload() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|user: Json<NewUser>| async move { format!("created {}", user.name) }),
        )
        .unwrap();

    let request = TestRequest::post().uri("/users").set_json(NewUser {
        name: "ada".to_owned(),
    });

    let body = test::call_and_read_body(&router, request).await.unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "created ada");
}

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

    let request = TestRequest::post()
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

    let request = TestRequest::post()
        .uri("/raw")
        .set_payload(r#"{"name":"bob"}"#);
    let body = test::call_and_read_body(&router, request).await.unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "BOB");
}

// -------------------- Path and query --------------------

#[tokio::test]
async fn path_parameters_are_extracted() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users/{id}")
                .method(Method::GET)
                .handler(|path: Path<UserPath>| async move { format!("user {}", path.id) }),
        )
        .unwrap();

    let body = test::call_and_read_body(&router, TestRequest::get().uri("/users/42"))
        .await
        .unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "user 42");
}

#[tokio::test]
async fn query_parameters_are_extracted() {
    let router = Router::new()
        .endpoint(Endpoint::path("/search").method(Method::GET).handler(
            |search: Query<Search>| async move { format!("{}:{}", search.q, search.page) },
        ))
        .unwrap();

    let body = test::call_and_read_body(&router, TestRequest::get().uri("/search?q=rust&page=2"))
        .await
        .unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "rust:2");
}

// -------------------- Data and extensions --------------------

#[tokio::test]
async fn router_app_data_is_available_to_handlers() {
    let router = Router::new()
        .app_data(String::from("database"))
        .app_data(7_u32)
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|db: Data<String>, n: Data<u32>| async move { format!("{}-{}", *db, *n) }),
        )
        .unwrap();

    let body = test::call_and_read_body(&router, TestRequest::get().uri("/"))
        .await
        .unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "database-7");
}

#[tokio::test]
async fn app_data_is_available_to_middleware() {
    let router = Router::new()
        .app_data(String::from("secret"))
        .middleware(
            |req: HttpRequest, payload: Payload, next: Next| async move {
                if req.app_data::<String>().map(|s| s.as_str()) != Some("secret") {
                    return Ok(HttpResponse::InternalServerError().finish());
                }
                next.call(req, payload).await
            },
        )
        .endpoint(
            Endpoint::path("/")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let response = call_service(&router, TestRequest::get().uri("/"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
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

    let request = TestRequest::get()
        .uri("/me")
        .extension(CurrentUser("grace".to_owned()));

    let body = test::call_and_read_body(&router, request).await.unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "grace");
}

// -------------------- Middleware --------------------

#[tokio::test]
async fn router_middleware_inserts_extension_for_handler() {
    let router =
        Router::new()
            .middleware(
                |req: HttpRequest, payload: Payload, next: Next| async move {
                    let user = req
                        .headers()
                        .get("x-user")
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("anonymous")
                        .to_owned();

                    req.extensions_mut().insert(CurrentUser(user));

                    next.call(req, payload).await
                },
            )
            .endpoint(Endpoint::path("/me").method(Method::GET).handler(
                |user: Extension<CurrentUser>| async move { format!("hello {}", user.0.0) },
            ))
            .unwrap();

    let body = test::call_and_read_body(
        &router,
        TestRequest::get()
            .uri("/me")
            .insert_header(("x-user", "linus")),
    )
    .await
    .unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "hello linus");

    let body = test::call_and_read_body(&router, TestRequest::get().uri("/me"))
        .await
        .unwrap();

    assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "hello anonymous");
}

#[tokio::test]
async fn endpoint_middleware_runs_after_matching() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/items/{id}")
                .method(Method::GET)
                .middleware(
                    |req: HttpRequest, payload: Payload, next: Next| async move {
                        // Path parameters are populated before endpoint middleware.
                        let id = req.param("id").unwrap_or_default();
                        let mut response = next.call(req, payload).await?;
                        response.headers_mut().insert("x-item", id.parse().unwrap());
                        Ok(response)
                    },
                )
                .handler(|| async { "item" }),
        )
        .unwrap();

    let response = call_service(&router, TestRequest::get().uri("/items/9"))
        .await
        .unwrap();

    assert_eq!(response.headers()["x-item"], "9");
    assert_eq!(body_string(response).await, "item");
}

#[tokio::test]
async fn middleware_can_short_circuit() {
    let router = Router::new()
        .middleware(
            |req: HttpRequest, payload: Payload, next: Next| async move {
                if req.headers().get("authorization").is_none() {
                    return Ok(HttpResponse::Unauthorized().body("denied"));
                }
                next.call(req, payload).await
            },
        )
        .endpoint(
            Endpoint::path("/private")
                .method(Method::GET)
                .handler(|| async { "secret" }),
        )
        .unwrap();

    let denied = call_service(&router, TestRequest::get().uri("/private"))
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(body_string(denied).await, "denied");

    let allowed = call_service(
        &router,
        TestRequest::get()
            .uri("/private")
            .insert_header(("authorization", "token")),
    )
    .await
    .unwrap();
    assert_eq!(body_string(allowed).await, "secret");
}

// -------------------- Errors --------------------

#[tokio::test]
async fn extractor_failure_is_returned_without_error_handler() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(|_user: Json<NewUser>| async { "ok" }),
        )
        .unwrap();

    let result = call_service(
        &router,
        TestRequest::post().uri("/users").set_payload("not json"),
    )
    .await;

    assert!(matches!(result, Err(UnirouteError::Extractor(_))));
}

#[tokio::test]
async fn missing_extension_is_extractor_error() {
    let router = Router::new()
        .endpoint(
            Endpoint::path("/me")
                .method(Method::GET)
                .handler(|user: Extension<CurrentUser>| async move { user.0.0.clone() }),
        )
        .unwrap();

    let result = call_service(&router, TestRequest::get().uri("/me")).await;

    assert!(matches!(result, Err(UnirouteError::Extractor(_))));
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

    let response = call_service(
        &router,
        TestRequest::post().uri("/users").set_payload("nope"),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_string(response).await, "bad request");
}

#[tokio::test]
async fn invalid_builder_input_is_reported() {
    let router = Router::new();

    let bad_header = call_service(
        &router,
        TestRequest::get().insert_header(("bad header name", "v")),
    )
    .await;
    assert!(bad_header.is_err());

    let bad_uri = call_service(&router, TestRequest::get().uri("not a uri")).await;
    assert!(bad_uri.is_err());
}
