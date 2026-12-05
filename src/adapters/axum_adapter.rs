use std::{io, rc::Rc};

use axum::{
    Router as AxumRouter,
    body::Body,
    extract::Extension,
    http::{Request, Response, StatusCode},
};
use futures_util::stream;
use http_body_util::{BodyExt, StreamBody};
use tokio::{net::TcpListener, sync::mpsc, task::LocalSet};

use crate::adapters::bridge::{
    self, BODY_CHANNEL_CAPACITY, BodyFrame, REQUEST_QUEUE_CAPACITY, RequestMessage, ResponseMessage,
};

// -------------------- Bridge State

/// Internal state used to forward Axum requests to the Uniroute worker.
///
/// This state is inserted into the Axum application by [`serve`].
#[doc(hidden)]
#[derive(Clone)]
pub struct BridgeState {
    sender: mpsc::Sender<RequestMessage>,
}

// -------------------- Server

/// Serves an Axum application alongside a Uniroute router.
///
/// The supplied Axum application can contain ordinary Axum routes and
/// should use [`handler`] as its fallback for requests that should be
/// processed by Uniroute.
///
/// The Uniroute router is initialized inside a local task set. This allows
/// Uniroute to retain its worker-local state and execute non-`Send` futures,
/// while Axum continues to handle connections using its normal server.
///
/// Axum application state can be configured normally using
/// [`AxumRouter::with_state`](axum::Router::with_state).
///
/// # Request processing
///
/// - Requests matching ordinary Axum routes are handled by Axum.
/// - Requests reaching the fallback are forwarded to Uniroute.
/// - Uniroute request and response bodies are streamed through bounded
///   channels, providing backpressure between the two execution contexts.
///
/// The server must be run through this function rather than directly through
/// `axum::serve`, because the local task set must remain active while the
/// Uniroute worker is processing requests.
pub async fn serve(
    listener: TcpListener,
    app: AxumRouter,
    router: crate::router::Router,
) -> io::Result<()> {
    // ----- Request Channel
    let (sender, receiver) = mpsc::channel(REQUEST_QUEUE_CAPACITY);

    // ----- Axum Application State
    let app = app.layer(Extension(BridgeState { sender }));

    // ----- Local Worker
    let local = LocalSet::new();

    local
        .run_until(async move {
            let worker = Rc::new(router.worker());

            tokio::task::spawn_local(bridge::worker_loop(worker, receiver, None));

            // ----- Axum Server
            axum::serve(listener, app).await
        })
        .await
}

// -------------------- Axum Handler

/// Forwards an Axum fallback request to the Uniroute worker.
///
/// Register this function as the Axum application's fallback handler.
/// The bridge state is injected automatically by [`serve`].
pub async fn handler(
    Extension(state): Extension<BridgeState>,
    request: Request<Body>,
) -> Result<Response<Body>, StatusCode> {
    // ----- Request Body
    let (parts, body) = request.into_parts();

    let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

    tokio::spawn(pump_request_body(body, body_sender));

    // ----- Response Channel
    let (response_sender, response_receiver) = tokio::sync::oneshot::channel();

    // ----- Forward Request
    state
        .sender
        .send(RequestMessage {
            parts,
            body: body_receiver,
            response: response_sender,
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // ----- Receive Response
    let response: ResponseMessage = response_receiver
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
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
