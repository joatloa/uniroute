use actix_web::{web, App, HttpServer};

use http::Method;
use serde::Deserialize;

use uniroute::{
    adapters::actix,
    extract::{AppData, JsonBody},
    Endpoint, HttpResponse, Router,
};

// -------------------- Request Models --------------------

// ---- Hello
async fn hello() -> String {
    "Hello from Uniroute!".to_string()
}

// ---- Health
async fn health() -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "status": "ok",
        }))
        .unwrap()
}

// ---- Info
async fn info(AppData(config): AppData<AppConfig>) -> HttpResponse {
    HttpResponse::Ok()
        .json(&serde_json::json!({
            "name": config.app_name,
            "version": config.version,
        }))
        .unwrap()
}

// ---- Create User
#[derive(Deserialize)]
struct CreateUser {
    name: String,
    email: String,
}

async fn create_user(JsonBody(user): JsonBody<CreateUser>) -> HttpResponse {
    let body = serde_json::json!({
        "message": format!("User {} created!", user.name),
        "user": {
            "name": user.name,
            "email": user.email,
        }
    });

    HttpResponse::Created().json(&body).unwrap()
}

// -------------------- Router --------------------
struct AppConfig {
    app_name: String,
    version: String,
}

fn create_router() -> Router {
    Router::new()
        .app_data(AppConfig {
            app_name: "Uniroute API".to_string(),
            version: "0.1.0".to_string(),
        })
        .extend_endpoints(vec![
            Endpoint::path("/health")
                .method(Method::GET)
                .handler(health),
            Endpoint::path("/hello").method(Method::GET).handler(hello),
            Endpoint::path("/info").method(Method::GET).handler(info),
            Endpoint::path("/users")
                .method(Method::POST)
                .handler(create_user),
        ])
        .expect("Failed to register endpoints")
}

// Main

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let router = web::Data::new(create_router());

    HttpServer::new(move || {
        App::new()
            .app_data(router.clone())
            .default_service(web::route().to(actix::handler))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
