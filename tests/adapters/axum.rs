use axum::Router as AxumRouter;
use tokio::{net::TcpListener, task::JoinHandle};
use uniroute::{Router, adapters::axum_adapter};

use crate::support::{router, url};

// -------------------- Server --------------------

struct Server {
    port: u16,
    task: JoinHandle<()>,
}

impl Server {
    async fn stop(self) {
        self.task.abort();
    }
}

async fn start(router: Router) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = AxumRouter::new().fallback(axum_adapter::handler);
    let task = tokio::spawn(async move {
        axum_adapter::serve(listener, app, router).await.unwrap();
    });

    Server { port, task }
}

// -------------------- Tests --------------------

adapter_tests!(3_000_000);

#[tokio::test]
async fn own_routes_come_before_the_fallback() {
    // ----- Setup
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = AxumRouter::new()
        .route("/created", axum::routing::get(|| async { "own" }))
        .fallback(axum_adapter::handler);
    let task = tokio::spawn(axum_adapter::serve(listener, app, router()));

    // ----- Verify Responses
    for (path, expected) in [("/created", "own"), ("/tags", "")] {
        let response = reqwest::get(url(port, path)).await.unwrap();
        assert_eq!(response.text().await.unwrap(), expected);
    }
    task.abort();
}
