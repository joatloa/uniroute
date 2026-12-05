use actix_web::{App, test, web};
use criterion::{Criterion, criterion_group, criterion_main};
use http::Method;
use tokio::runtime::Runtime;
use uniroute::{Endpoint, Router, adapters::actix};

// -------------------- Adapter Overhead --------------------

fn adapter_comparison(c: &mut Criterion) {
    // ----- Setup
    let runtime = Runtime::new().unwrap();

    // ----- Direct Actix Service
    let direct = runtime.block_on(test::init_service(
        App::new().route("/bench", web::get().to(|| async { "ok" })),
    ));

    // ----- Uniroute Actix Adapter
    let router = Router::new()
        .endpoint(
            Endpoint::path("/bench")
                .method(Method::GET)
                .handler(|| async { "ok" }),
        )
        .unwrap();

    let worker = web::Data::new(router.worker());

    let adapted = runtime.block_on(test::init_service(
        App::new()
            .app_data(worker)
            .default_service(web::to(actix::handler)),
    ));

    // ----- Benchmark
    let mut group = c.benchmark_group("adapter_overhead");

    group.bench_function("actix_direct", |b| {
        b.to_async(&runtime).iter(|| async {
            let response =
                test::call_service(&direct, test::TestRequest::get().uri("/bench").to_request())
                    .await;

            let _ = test::read_body(response).await;
        })
    });

    group.bench_function("uniroute_actix_adapter", |b| {
        b.to_async(&runtime).iter(|| async {
            let response = test::call_service(
                &adapted,
                test::TestRequest::get().uri("/bench").to_request(),
            )
            .await;

            let _ = test::read_body(response).await;
        })
    });

    group.finish();
}

criterion_group!(benches, adapter_comparison);
criterion_main!(benches);
