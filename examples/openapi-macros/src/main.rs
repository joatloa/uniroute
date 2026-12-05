use actix_web::{web, App, HttpServer};

use uniroute::adapters::actix_adapter;

use crate::router::create_router;

mod handlers;
mod middleware;
mod models;
mod openapi;
mod router;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let router = create_router();

    HttpServer::new(move || {
        let router = web::Data::new(router.worker());

        App::new()
            .app_data(router)
            .default_service(web::route().to(actix_adapter::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
