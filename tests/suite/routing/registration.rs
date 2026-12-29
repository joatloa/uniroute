use uniroute::{Endpoint, Method, RouteError, Router};

use crate::support::{answer, named};

// -------------------- Rejected Endpoints --------------------

#[test]
fn rejects_endpoint_without_methods() {
    // ----- Register Endpoint
    let result = Router::new().endpoint(Endpoint::path("/empty").handler(|| async { "x" }));

    // ----- Verify Error
    assert!(matches!(result, Err(RouteError::NoMethods(path)) if path == "/empty"));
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

#[test]
fn rejects_duplicate_method_in_endpoint() {
    // ----- Setup
    let endpoint = Endpoint::path("/same")
        .methods([Method::GET, Method::GET])
        .handler(|| async { "x" });

    // ----- Register Endpoint
    let result = Router::new().endpoint(endpoint);

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(RouteError::DuplicateMethodInEndpoint { path, method })
            if path == "/same" && method == Method::GET
    ));
}

#[test]
fn rejects_duplicate_registration_for_same_path_and_method() {
    // ----- Setup
    let router = Router::new().endpoint(named(Method::GET, "/same")).unwrap();

    // ----- Register Endpoint
    let result = router.endpoint(named(Method::GET, "/same"));

    // ----- Verify Error
    assert!(matches!(
        result,
        Err(RouteError::DuplicateMethod { path, method })
            if path == "/same" && method == Method::GET
    ));
}

#[test]
fn rejects_invalid_route_patterns() {
    // ----- Register Endpoint
    let result = Router::new().endpoint(named(Method::GET, "/users/{id"));

    // ----- Verify Error
    assert!(matches!(result, Err(RouteError::Matchit(_))));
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

// -------------------- Accepted Endpoints --------------------

#[tokio::test]
async fn permits_different_methods_for_same_path() {
    // ----- Setup
    let router = Router::new()
        .endpoint(named(Method::GET, "/same"))
        .unwrap()
        .endpoint(named(Method::POST, "/same"))
        .unwrap();

    // ----- Verify Responses
    assert_eq!(answer(&router, Method::GET, "/same").await, "GET /same");
    assert_eq!(answer(&router, Method::POST, "/same").await, "POST /same");
}

#[tokio::test]
async fn one_endpoint_can_have_several_methods() {
    // ----- Setup
    let endpoint = Endpoint::path("/both")
        .methods([Method::GET, Method::POST])
        .handler(|| async { "both" });
    let router = Router::new().endpoint(endpoint).unwrap();

    // ----- Verify Responses
    assert_eq!(answer(&router, Method::GET, "/both").await, "both");
    assert_eq!(answer(&router, Method::POST, "/both").await, "both");
}

#[tokio::test]
async fn path_prefix_and_suffix_change_the_route() {
    // ----- Setup
    let endpoint = named(Method::GET, "/users")
        .path_prefix("/api/")
        .path_suffix(".json");
    let router = Router::new().endpoint(endpoint).unwrap();

    // ----- Verify Responses
    assert_eq!(
        answer(&router, Method::GET, "/api/users.json").await,
        "GET /users"
    );
    assert_eq!(answer(&router, Method::GET, "/users").await, "404");
}

// -------------------- Borrowed Routers --------------------

#[tokio::test]
async fn add_endpoints_keeps_those_before_the_failure() {
    // ----- Setup
    let mut router = Router::new();

    // ----- Register Endpoints
    let result = router.add_endpoints([
        named(Method::GET, "/first"),
        named(Method::GET, "/first"),
        named(Method::GET, "/last"),
    ]);

    // ----- Verify Result
    assert!(matches!(result, Err(RouteError::DuplicateMethod { .. })));
    assert_eq!(answer(&router, Method::GET, "/first").await, "GET /first");
    assert_eq!(answer(&router, Method::GET, "/last").await, "404");

    // ----- Verify Chaining
    router
        .add_endpoints([named(Method::GET, "/last")])
        .unwrap()
        .add_endpoint(named(Method::GET, "/more"))
        .unwrap();
    assert_eq!(answer(&router, Method::GET, "/more").await, "GET /more");
}

// -------------------- Clones --------------------

#[tokio::test]
async fn changing_a_clone_leaves_the_original_alone() {
    // ----- Setup
    let original = Router::new()
        .app_data(1_u32)
        .endpoint(named(Method::GET, "/shared"))
        .unwrap();

    // ----- Change Clone
    let clone = original
        .clone()
        .app_data(2_u32)
        .endpoint(named(Method::GET, "/new"))
        .unwrap();

    // ----- Verify Routers
    assert_eq!(answer(&clone, Method::GET, "/shared").await, "GET /shared");
    assert_eq!(answer(&clone, Method::GET, "/new").await, "GET /new");
    assert_eq!(answer(&original, Method::GET, "/new").await, "404");
    assert_eq!(clone.get_app_data::<u32>(), Some(&2));
    assert_eq!(original.get_app_data::<u32>(), Some(&1));
}
