use std::io;

use axum::{
    Router as AxumRouter,
    body::Body,
    extract::Extension,
    http::{Request, Response, StatusCode},
};
use futures_util::stream;
use http_body_util::{BodyExt, StreamBody};
use tokio::{net::TcpListener, sync::mpsc};

use crate::{
    Router,
    adapters::bridge::{self, BODY_CHANNEL_CAPACITY, BodyFrame, WorkerPool},
};

// -------------------- Server --------------------

/// Serves an Axum application alongside a Uniroute router.
///
/// Starts one Uniroute worker on a dedicated OS thread. This worker has
/// its own current-thread Tokio runtime and `LocalSet`, allowing Uniroute
/// handlers and middleware to use non-`Send` futures.
///
/// Axum continues to use the Tokio runtime on which this function is
/// called. Uniroute workers do not share Axum's runtime threads.
///
/// Use [`serve_with_workers`] to configure multiple Uniroute workers.
///
/// The supplied Axum application can contain ordinary Axum routes and
/// should use [`handler`] as its fallback for requests that should be
/// processed by Uniroute.
pub async fn serve(listener: TcpListener, app: AxumRouter, router: Router) -> io::Result<()> {
    serve_with_workers(listener, app, router, 1).await
}

/// Serves an Axum application alongside a Uniroute router using multiple
/// Uniroute workers.
///
/// Each Uniroute worker runs on its own dedicated OS thread with its own
/// current-thread Tokio runtime, `LocalSet`, and worker-local application
/// data. This allows handlers and middleware to use non-`Send` futures.
///
/// Uniroute workers are independent of Axum's Tokio runtime threads.
/// Configuring Axum's runtime thread count does not change the number of
/// Uniroute workers. The total number of execution threads therefore
/// includes both Axum's runtime threads and the Uniroute worker threads.
///
/// Requests reaching the Uniroute fallback are distributed across workers
/// using round-robin scheduling. Native Axum routes continue to be handled
/// by Axum on its runtime.
///
/// The worker count must be greater than zero.
pub async fn serve_with_workers(
    listener: TcpListener,
    app: AxumRouter,
    router: Router,
    workers: usize,
) -> io::Result<()> {
    // ----- Worker Pool
    let pool = WorkerPool::new(router, workers)?;

    // ----- Axum Application State
    let state = BridgeState {
        bridge: pool.bridge(),
    };

    let app = app.layer(Extension(state));

    // ----- Start Axum
    let result = axum::serve(listener, app).await;

    // ----- Shutdown Workers
    pool.shutdown().await;

    result
}

// -------------------- Axum Handler --------------------

/// Internal state used to forward Axum requests to the Uniroute workers.
///
/// This state is inserted into the Axum application by [`serve`].
#[doc(hidden)]
#[derive(Clone)]
pub struct BridgeState {
    bridge: bridge::Bridge,
}

/// Forwards an Axum fallback request to a Uniroute worker.
///
/// Register this function as the Axum application's fallback handler.
/// The bridge state is injected automatically by [`serve`].
pub async fn handler(
    Extension(state): Extension<BridgeState>,
    request: Request<Body>,
) -> Result<Response<Body>, StatusCode> {
    // ----- Request Parts
    let (parts, body) = request.into_parts();

    // ----- Request Body
    let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

    tokio::spawn(pump_request_body(body, body_sender));

    // ----- Forward Request
    let response = state
        .bridge
        .send(parts, body_receiver)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // ----- Response Body
    let body_stream = stream::unfold(response.body, |mut receiver| async move {
        receiver.recv().await.map(|frame| (frame, receiver))
    });

    let body = Body::new(StreamBody::new(body_stream));

    Ok(Response::from_parts(response.parts, body))
}

// -------------------- Request Body
async fn pump_request_body(mut body: Body, sender: mpsc::Sender<BodyFrame>) {
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(io::Error::other);

        if sender.send(frame).await.is_err() {
            break;
        }
    }
}
