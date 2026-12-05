use actix_web::{web, App, HttpServer};

use uniroute::adapters::actix;

mod handlers;
mod middleware;
mod models;
mod router;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let router = web::Data::new(router::create_router());

    HttpServer::new(move || {
        App::new()
            .app_data(router.clone())
            .default_service(web::route().to(actix::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
