use actix_web::{web, App, HttpServer};

use bytes::Bytes;
use http::{Method, Response, StatusCode};
use http_body_util::Full;
use serde::Deserialize;

use uniroute::{adapters::actix, extract::JsonBody, Endpoint, Router};

async fn hello() -> Response<Full<Bytes>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Full::new("Hello from Uniroute!".into()))
        .unwrap()
}

#[derive(Deserialize)]
struct CreateUser {
    name: String,
}

async fn create_user(JsonBody(user): JsonBody<CreateUser>) -> Response<Full<Bytes>> {
    let body = serde_json::json!({
        "message": format!("User {} created!", user.name),
        "name": user.name,
    });

    Response::builder()
        .status(StatusCode::CREATED)
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(serde_json::to_vec(&body).unwrap())))
        .unwrap()
}

// --------------------------------------------------
// Main
// --------------------------------------------------

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // ----- Build Uniroute Router
    let router = Router::new()
        .endpoint(Endpoint::path("/hello").method(Method::GET).handler(hello))
        .expect("Failed to register /hello");

    let router = router
        .endpoint(
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(create_user),
        )
        .expect("Failed to register /users");

    // ----- Share Router with Actix
    let router = web::Data::new(router);

    // ----- Start Actix Server
    HttpServer::new(move || {
        App::new()
            .app_data(router.clone())
            .default_service(web::route().to(actix::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
