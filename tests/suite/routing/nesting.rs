use uniroute::{Endpoint, HttpRequest, Method, RouteError, Router, test};

use crate::support::{answer, named};

// -------------------- Helpers --------------------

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

// -------------------- Nest --------------------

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

// -------------------- Merge --------------------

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
