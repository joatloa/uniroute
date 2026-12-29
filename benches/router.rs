//! What the router itself costs, without a server.
//!
//! The router has as many endpoints as Authr, almost all documented, two router middlewares
//! and one endpoint middleware.
//!
//! ```text
//! cargo bench --bench router
//! ```

use criterion::{Criterion, criterion_group, criterion_main};
use uniroute::{
    Endpoint, HttpRequest, Method, Next, OpenApiMetadata, Payload, Router, test, test::TestRequest,
};

// -------------------- Setup --------------------

fn router() -> Router {
    let documented = |method: Method, path: String| {
        let metadata = OpenApiMetadata {
            operation_id: Some(format!("{method}{path}")),
            summary: Some("An endpoint".into()),
            description: Some("What the endpoint does, in a sentence or two.".into()),
            tags: vec!["auth".into()],
            ..Default::default()
        };
        Endpoint::path(path)
            .method(method)
            .middleware(pass)
            .open_api(metadata)
    };
    let endpoints = (0..27)
        .map(|n| {
            documented(Method::POST, format!("/api/auth/action-{n}")).handler(|| async { "ok" })
        })
        .chain([Endpoint::path("/api/auth/sessions/{id}")
            .method(Method::GET)
            .middleware(pass)
            .handler(
                |request: HttpRequest| async move { request.param("id").unwrap_or_default() },
            )])
        .collect();

    Router::new()
        .middleware(pass)
        .middleware(pass)
        .endpoints(endpoints)
        .unwrap()
}

async fn pass(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<uniroute::HttpResponse, uniroute::UnirouteError> {
    next.call(request, payload).await
}

// -------------------- Benchmarks --------------------

fn requests(c: &mut Criterion) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let router = router();
    let mut group = c.benchmark_group("router");

    for (name, method, path) in [
        ("static", Method::POST, "/api/auth/action-13"),
        ("parameter", Method::GET, "/api/auth/sessions/42"),
        ("not_found", Method::GET, "/missing"),
        ("openapi_json", Method::GET, "/api/openapi.json"),
    ] {
        group.bench_function(name, |b| {
            b.to_async(&runtime).iter(|| async {
                let request = TestRequest::default().method(method.clone()).uri(path);
                test::call_service(&router, request).await.unwrap()
            })
        });
    }

    group.finish();
}

criterion_group!(benches, requests);
criterion_main!(benches);
