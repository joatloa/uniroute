#[macro_export]
macro_rules! init_app {
    ($router:expr) => {{
        actix_web::test::init_service(
            actix_web::App::new()
                .app_data(actix_web::web::Data::new($router))
                .default_service(actix_web::web::to(
                    uniroute::adapters::actix_adapter::handler,
                )),
        )
        .await
    }};
}
