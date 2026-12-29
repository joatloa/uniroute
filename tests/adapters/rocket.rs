use rocket::{Shutdown, fairing::AdHoc};
use tokio::{sync::oneshot, task::JoinHandle};
use uniroute::{Router, adapters::rocket_adapter};

use crate::support::{router, url};

// -------------------- Server --------------------

struct Server {
    port: u16,
    shutdown: Shutdown,
    task: JoinHandle<()>,
}

impl Server {
    async fn stop(self) {
        self.shutdown.notify();
        self.task.await.unwrap();
    }
}

async fn start(router: Router) -> Server {
    // ----- Configuration
    let figment = rocket::Config::figment()
        .merge(("address", "127.0.0.1"))
        .merge(("port", 0))
        .merge(("log_level", "off"));

    // ----- Launch
    let (sender, ready) = oneshot::channel();
    let rocket = rocket::custom(figment).attach(AdHoc::on_liftoff("Ready", |rocket| {
        Box::pin(async move {
            let _ = sender.send((rocket.config().port, rocket.shutdown()));
        })
    }));
    let task = tokio::spawn(async move {
        rocket_adapter::serve(rocket, router).await.unwrap();
    });
    let (port, shutdown) = ready.await.unwrap();

    Server {
        port,
        shutdown,
        task,
    }
}

// -------------------- Tests --------------------

// Rocket's default limit is 8 KiB.
adapter_tests!(8192);

#[tokio::test]
async fn bodies_that_rocket_cuts_off_are_not_mistaken_for_complete_ones() {
    // ----- Setup
    let server = start(router()).await;

    // ----- Execute Request
    let response = reqwest::Client::new()
        .post(url(server.port, "/stream"))
        .body(vec![0; 8193])
        .send()
        .await
        .unwrap();

    // ----- Verify Response
    assert!(
        response
            .bytes()
            .await
            .map_or(true, |body| body.len() <= 8192)
    );
    server.stop().await;
}
