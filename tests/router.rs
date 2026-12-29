use uniroute::{
    Endpoint, HttpRequest, HttpResponse, Method, OpenApiMetadata, RouteError, Router, StatusCode,
    test,
};

// -------------------- Routing --------------------

#[tokio::test]
async fn dispatches_matching_route() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/hello")
                .method(Method::GET)
                .handler(|| async { "hello" }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/hello"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(test::read_body(response).await.unwrap().as_ref(), b"hello");
}

#[tokio::test]
async fn unmatched_path_returns_404() {
    // ----- Setup
    let router = Router::new();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/missing"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn matched_path_with_wrong_method_returns_405_and_allow() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/resource")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::post().uri("/resource"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET, HEAD");
}

#[test]
fn rejects_endpoint_without_methods() {
    // ----- Setup
    let result = Router::new().endpoint(Endpoint::path("/empty").handler(|| async { "x" }));

    // ----- Verify Result
    assert!(result.is_err());
}

#[test]
fn rejects_duplicate_method_in_endpoint() {
    // ----- Setup
    let endpoint = Endpoint::path("/same")
        .methods([Method::GET, Method::GET])
        .handler(|| async { "x" });

    // ----- Verify Result
    assert!(Router::new().endpoint(endpoint).is_err());
}

#[test]
fn rejects_duplicate_registration_for_same_path_and_method() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/same")
                .method(Method::GET)
                .handler(|| async { "one" }),
        )
        .unwrap();

    let result = router.endpoint(
        Endpoint::path("/same")
            .method(Method::GET)
            .handler(|| async { "two" }),
    );

    // ----- Verify Result
    assert!(result.is_err());
}

#[test]
fn permits_different_methods_for_same_path() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/same")
                .method(Method::GET)
                .handler(|| async { "get" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/same")
                .method(Method::POST)
                .handler(|| async { "post" }),
        );

    // ----- Verify Result
    assert!(router.is_ok());
}

#[tokio::test]
async fn route_parameters_match_encoded_segments() {
    // ----- Setup
    let router = Router::new()
        .endpoint(Endpoint::path("/items/{id}").method(Method::GET).handler(
            |request: uniroute::HttpRequest| async move { request.param("id").unwrap_or_default() },
        ))
        .unwrap();

    // ----- Execute request
    let body = test::call_and_read_body(&router, test::TestRequest::get().uri("/items/42"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(body.as_ref(), b"42");
}

#[test]
fn rejects_invalid_route_patterns() {
    // ----- Setup
    let result = Router::new().endpoint(
        Endpoint::path("/users/{id")
            .method(Method::GET)
            .handler(|| async { "x" }),
    );

    // ----- Verify Result
    assert!(result.is_err());
}

#[tokio::test]
async fn allow_header_contains_all_registered_methods() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/multi")
                .method(Method::POST)
                .handler(|| async { "post" }),
        )
        .unwrap()
        .endpoint(
            Endpoint::path("/multi")
                .method(Method::GET)
                .handler(|| async { "get" }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::put().uri("/multi"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers().get("allow").unwrap(), "GET, HEAD, POST");
}

// -------------------- Built-in OpenAPI Routes --------------------

#[tokio::test]
async fn scalar_reference_route_is_served_by_default() {
    // ----- Setup
    let router = Router::new();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/api/reference"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );

    let body = test::read_body(response).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();

    assert!(html.contains("@scalar/api-reference"));
    assert!(html.contains("/api/openapi.json"));
}

#[tokio::test]
async fn openapi_json_route_returns_generated_document() {
    // ----- Setup
    let router = Router::new()
        .endpoint(
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(|| async { "ok" })
                .open_api(uniroute::OpenApiMetadata {
                    operation_id: Some("health".into()),
                    summary: Some("Health check".into()),
                    ..Default::default()
                }),
        )
        .unwrap();

    // ----- Execute request
    let response = test::call_service(&router, test::TestRequest::get().uri("/api/openapi.json"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(response.status(), StatusCode::OK);

    let document = test::read_body_json(response).await.unwrap();

    assert_eq!(document["info"]["title"], "Uniroute API");
    assert_eq!(document["paths"]["/health"]["get"]["operationId"], "health");
}

#[tokio::test]
async fn openapi_routes_can_be_disabled() {
    // ----- Setup
    let router = Router::new().openapi_config(uniroute::OpenApiConfig::default().disabled());

    // ----- Execute request
    let reference = test::call_service(&router, test::TestRequest::get().uri("/api/reference"))
        .await
        .unwrap();

    let document = test::call_service(&router, test::TestRequest::get().uri("/api/openapi.json"))
        .await
        .unwrap();

    // ----- Verify Response
    assert_eq!(reference.status(), StatusCode::NOT_FOUND);
    assert_eq!(document.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn openapi_routes_use_configured_paths_and_document_info() {
    // ----- Setup
    let config = uniroute::OpenApiConfig::new("Custom API", "2.0")
        .reference_path("/docs")
        .json_path("/schema.json");

    let router = Router::new().openapi_config(config);

    // ----- Execute request
    let reference = test::call_service(&router, test::TestRequest::get().uri("/docs"))
        .await
        .unwrap();

    let document =
        test::call_and_read_body_json(&router, test::TestRequest::get().uri("/schema.json"))
            .await
            .unwrap();

    // ----- Verify Response
    assert_eq!(reference.status(), StatusCode::OK);

    assert_eq!(document["info"]["title"], "Custom API");
    assert_eq!(document["info"]["version"], "2.0");
}

// -------------------- Patterns --------------------

fn named(method: Method, path: &str) -> Endpoint {
    let name = format!("{method} {path}");
    Endpoint::path(path).method(method).handler(move || {
        let name = name.clone();
        async move { name }
    })
}

/// The handler that answers, or the status if none does.
async fn answer(router: &Router, method: Method, path: &str) -> String {
    let request = test::TestRequest::default()
        .method(method)
        .uri(path.to_owned());
    let response = test::call_service(router, request).await.unwrap();
    if response.status() != StatusCode::OK {
        return response.status().as_u16().to_string();
    }
    let body = test::read_body(response).await.unwrap();

    String::from_utf8(body.to_vec()).unwrap()
}

#[tokio::test]
async fn static_and_parameter_patterns_are_separate_in_either_order() {
    for methods in [
        [Method::GET, Method::GET],
        [Method::GET, Method::DELETE],
        [Method::DELETE, Method::GET],
    ] {
        let [parameter, fixed] = methods;
        let mut endpoints = [
            (parameter.clone(), "/users/{id}"),
            (fixed.clone(), "/users/me"),
        ];
        for _ in 0..2 {
            let router = Router::new()
                .endpoints(
                    endpoints
                        .iter()
                        .map(|(method, path)| named(method.clone(), path))
                        .collect(),
                )
                .unwrap();

            assert_eq!(
                answer(&router, parameter.clone(), "/users/42").await,
                format!("{parameter} /users/{{id}}")
            );
            assert_eq!(
                answer(&router, fixed.clone(), "/users/me").await,
                format!("{fixed} /users/me")
            );
            if fixed != parameter {
                assert_eq!(answer(&router, fixed.clone(), "/users/42").await, "405");
            }
            endpoints.reverse();
        }
    }
}

#[tokio::test]
async fn ambiguous_patterns_are_rejected() {
    let mut router = Router::new()
        .endpoint(named(Method::GET, "/users/{id}"))
        .unwrap();

    let error = router
        .add_endpoint(named(Method::DELETE, "/users/{name}"))
        .err()
        .unwrap();
    assert!(matches!(error, RouteError::Matchit(_)), "{error}");

    // The failure left nothing behind.
    assert_eq!(answer(&router, Method::DELETE, "/users/1").await, "405");
    router
        .add_endpoint(named(Method::DELETE, "/users/{id}"))
        .unwrap();
    assert_eq!(
        answer(&router, Method::DELETE, "/users/1").await,
        "DELETE /users/{id}"
    );
}

#[test]
fn rejects_endpoint_without_handler() {
    let error = Router::new()
        .endpoint(Endpoint::path("/later").method(Method::GET))
        .err()
        .unwrap();

    assert_eq!(
        error.to_string(),
        "route has no HTTP methods or no handler: /later"
    );
}

// -------------------- HEAD --------------------

#[tokio::test]
async fn head_is_answered_by_get_without_the_body() {
    let router = Router::new()
        .endpoint(named(Method::GET, "/page"))
        .unwrap()
        .endpoint(named(Method::POST, "/form"))
        .unwrap();
    let head = |path: &'static str| {
        let request = test::TestRequest::default().method(Method::HEAD).uri(path);
        test::call_service(&router, request)
    };

    let response = head("/page").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-length"], "9");
    assert!(test::read_body(response).await.unwrap().is_empty());

    let response = head("/form").await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

    let response = head("/api/openapi.json").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(test::read_body(response).await.unwrap().is_empty());
}

#[tokio::test]
async fn explicit_head_endpoint_is_preferred() {
    let router = Router::new()
        .endpoint(named(Method::GET, "/page"))
        .unwrap()
        .endpoint(
            Endpoint::path("/page")
                .method(Method::HEAD)
                .handler(|| async { HttpResponse::Accepted().finish() }),
        )
        .unwrap();

    assert_eq!(answer(&router, Method::HEAD, "/page").await, "202");
}

// -------------------- Composition --------------------

/// Adds a letter to the `trace` header of the response.
fn traced(router: Router, letter: &'static str) -> Router {
    router.middleware(move |request, payload, next| async move {
        let mut response = next.call(request, payload).await?;
        response
            .headers_mut()
            .append("trace", letter.parse().unwrap());
        Ok(response)
    })
}

#[tokio::test]
async fn nested_routers_keep_their_middleware_and_data() {
    let users = Router::new()
        .app_data("inner".to_owned())
        .app_data(7_u32)
        .endpoint(named(Method::GET, "/"))
        .unwrap()
        .endpoint(Endpoint::path("/{id}").method(Method::GET).handler(
            |request: HttpRequest| async move {
                format!(
                    "{} {} {} {}",
                    request.match_pattern().unwrap(),
                    request.param("id").unwrap(),
                    request.app_data::<String>().unwrap(),
                    request.app_data::<u32>().unwrap(),
                )
            },
        ))
        .unwrap();
    let router = traced(Router::new(), "outer")
        .app_data("outer".to_owned())
        .endpoint(named(Method::GET, "/other"))
        .unwrap()
        .nest("/api/users/", traced(users, "inner"))
        .unwrap();

    assert_eq!(answer(&router, Method::GET, "/api/users").await, "GET /");
    assert_eq!(
        answer(&router, Method::GET, "/api/users/42").await,
        "/api/users/{id} 42 outer 7"
    );
    assert_eq!(answer(&router, Method::GET, "/42").await, "404");

    for (path, expected) in [
        ("/api/users", &["inner", "outer"][..]),
        ("/other", &["outer"]),
    ] {
        let request = test::TestRequest::get().uri(path);
        let response = test::call_service(&router, request).await.unwrap();
        let trace: Vec<_> = response.headers().get_all("trace").iter().collect();
        assert_eq!(trace, expected);
    }
}

#[tokio::test]
async fn merged_routers_share_patterns_but_not_methods() {
    let get = Router::new()
        .endpoint(named(Method::GET, "/items"))
        .unwrap();
    let post = Router::new()
        .endpoint(named(Method::POST, "/items"))
        .unwrap();

    let router = get.clone().merge(post).unwrap();
    assert_eq!(answer(&router, Method::GET, "/items").await, "GET /items");
    assert_eq!(answer(&router, Method::POST, "/items").await, "POST /items");
    // The clone is unchanged.
    assert_eq!(answer(&get, Method::POST, "/items").await, "405");

    assert!(matches!(
        router.merge(get),
        Err(RouteError::DuplicateMethod { .. })
    ));
}

#[tokio::test]
async fn nested_endpoints_are_documented_below_the_prefix() {
    let users = Router::new()
        .endpoint(named(Method::GET, "/list").open_api(OpenApiMetadata::default()))
        .unwrap();
    let mut router = Router::new();
    let paths = |router: Router| async move {
        let request = test::TestRequest::get().uri("/api/openapi.json");
        let document = test::call_and_read_body_json(&router, request)
            .await
            .unwrap();
        document["paths"].as_object().unwrap().len()
    };
    assert_eq!(paths(router.clone()).await, 0);

    // The cached document is replaced after a change.
    router = router.nest("/users", users).unwrap();
    assert_eq!(paths(router.clone()).await, 1);
    router
        .add_endpoint(named(Method::GET, "/health").open_api(OpenApiMetadata::default()))
        .unwrap();
    assert_eq!(paths(router.clone()).await, 2);

    let document = router.openapi("API", "1").unwrap();
    assert!(document.paths.paths.contains_key("/users/list"));
}

#[tokio::test]
async fn reference_script_is_pinned_and_replaceable() {
    let page = |router: Router| async move {
        let request = test::TestRequest::get().uri("/api/reference");
        let body = test::call_and_read_body(&router, request).await.unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    };

    let html = page(Router::new()).await;
    assert!(html.contains("@scalar/api-reference@"));
    assert!(html.contains(r#"integrity="sha384-"#));

    let html = page(Router::new().openapi_script("/assets/scalar.js?a=\"&b", None)).await;
    assert!(html.contains(r#"<script src="/assets/scalar.js?a=&quot;&amp;b"></script>"#));
    assert!(!html.contains("integrity"));
}

// -------------------- Connection --------------------

#[tokio::test]
async fn authority_has_one_form() {
    let router = Router::new()
        .endpoint(Endpoint::path("/").method(Method::GET).handler(
            |request: HttpRequest| async move {
                match request.authority() {
                    Some(authority) => {
                        format!("{} {:?}", authority.host(), authority.port_u16())
                    }
                    None => "none".to_owned(),
                }
            },
        ))
        .unwrap();

    for (uri, host, expected) in [
        ("/", Some("example.com:8080"), "example.com Some(8080)"),
        ("/", Some("example.com"), "example.com None"),
        ("/", Some("[::1]:80"), "[::1] Some(80)"),
        ("/", Some("user@example.com"), "none"),
        ("/", Some("not a host"), "none"),
        ("/", None, "none"),
        (
            "http://uri.example:81/",
            Some("header.example"),
            "uri.example Some(81)",
        ),
    ] {
        let mut request = test::TestRequest::get().uri(uri);
        if let Some(host) = host {
            request = request.insert_header(("host", host));
        }
        let body = test::call_and_read_body(&router, request).await.unwrap();
        assert_eq!(body, expected, "{uri} {host:?}");
    }
}
