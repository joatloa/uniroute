#[macro_export]
macro_rules! init_app {
    ($router:expr) => {{
        let worker = actix_web::web::Data::new($router.worker());

        actix_web::test::init_service(
            actix_web::App::new()
                .app_data(worker)
                .default_service(actix_web::web::to(uniroute::adapters::actix::handler)),
        )
        .await
    }};
}
