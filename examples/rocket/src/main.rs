use uniroute::adapters::rocket_adapter;

mod handlers;
mod middleware;
mod models;
mod router;

#[rocket::main]
#[allow(clippy::result_large_err)]
async fn main() -> Result<(), rocket::Error> {
    // ----- Uniroute Router
    let uniroute = router::create_router();

    // ----- Rocket Router
    let figment = rocket::Config::figment()
        .merge(("address", "127.0.0.1"))
        .merge(("port", 3000));

    let rocket = rocket::custom(figment).mount(
        "/",
        rocket::routes![handlers::index, handlers::rocket_health],
    );

    println!("Listening on http://127.0.0.1:3000");

    // ----- Start Server
    rocket_adapter::serve(rocket, uniroute).await?;

    Ok(())
}
