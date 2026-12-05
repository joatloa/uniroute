use std::{collections::HashMap, io, rc::Rc};

use axum::{
    Router as AxumRouter,
    body::Body,
    extract::Extension,
    http::{Request, Response, StatusCode},
};
use bytes::Bytes;
use futures_util::stream;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::LocalSet,
};

use crate::{
    HttpRequest, HttpResponse, error::UnirouteError, router::WorkerRouter, types::Payload,
};

// -------------------- Configuration --------------------

const REQUEST_QUEUE_CAPACITY: usize = 32;
const BODY_CHANNEL_CAPACITY: usize = 8;

type BodyFrame = Result<Frame<Bytes>, io::Error>;

// -------------------- Bridge State --------------------

/// Internal state used to forward Axum requests to the Uniroute worker.
///
/// This state is inserted into the Axum application by [`serve`].
#[doc(hidden)]
#[derive(Clone)]
pub struct BridgeState {
    sender: mpsc::Sender<RequestMessage>,
}

// -------------------- Messages --------------------

struct RequestMessage {
    parts: http::request::Parts,
    body: mpsc::Receiver<BodyFrame>,
    response: oneshot::Sender<io::Result<ResponseMessage>>,
}

struct ResponseMessage {
    parts: http::response::Parts,
    body: mpsc::Receiver<BodyFrame>,
}

// -------------------- Server --------------------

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
/// # Example
///
/// ```ignore
/// use axum::{routing::get, Router};
/// use uniroute::{
///     adapters::axum_adapter,
///     Endpoint,
///     Router as UnirouteRouter,
///     Method,
/// };
///
/// #[tokio::main]
/// async fn main() -> std::io::Result<()> {
///     // ----- Uniroute routes
///     let uniroute = UnirouteRouter::new()
///         .endpoint(
///             Endpoint::path("/api/users")
///                 .method(Method::GET)
///                 .handler(|| async { "Uniroute users" }),
///         )
///         .unwrap();
///
///     // ----- Axum routes
///     let app = Router::new()
///         .route("/health", get(|| async { "OK" }))
///         .fallback(uniroute_axum::handler);
///
///     // ----- Serve
///     let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
///
///     uniroute_axum::serve(listener, app, uniroute).await
/// }
/// ```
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
    // ----- Request channel
    let (sender, receiver) = mpsc::channel(REQUEST_QUEUE_CAPACITY);

    // ----- Axum application state
    let app = app.layer(Extension(BridgeState { sender }));

    // ----- Local worker
    let local = LocalSet::new();

    local
        .run_until(async move {
            let worker = Rc::new(router.worker());

            tokio::task::spawn_local(worker_loop(worker, receiver));

            // ----- Axum server

            axum::serve(listener, app).await
        })
        .await
}

// -------------------- Axum Handler --------------------

/// Forwards an Axum fallback request to the Uniroute worker.
///
/// Register this function as the Axum application's fallback handler.
/// The bridge state is injected automatically by [`serve`].
///
/// # Example
///
/// ```ignore
/// let app = axum::Router::new()
///     .route("/health", axum::routing::get(|| async { "OK" }))
///     .fallback(uniroute::adapters::axum_adapter::handler);
/// ```
pub async fn handler(
    Extension(state): Extension<BridgeState>,
    request: Request<Body>,
) -> Result<Response<Body>, StatusCode> {
    // ----- Request body channel
    let (parts, body) = request.into_parts();

    let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

    tokio::spawn(pump_request_body(body, body_sender));

    // ----- Response channel
    let (response_sender, response_receiver) = oneshot::channel();

    // ----- Forward request
    state
        .sender
        .send(RequestMessage {
            parts,
            body: body_receiver,
            response: response_sender,
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // ----- Receive response
    let response = response_receiver
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // ----- Response body stream
    let body_stream = stream::unfold(response.body, |mut receiver| async move {
        receiver.recv().await.map(|frame| (frame, receiver))
    });

    let body = Body::new(StreamBody::new(body_stream));

    Ok(Response::from_parts(response.parts, body))
}

// -------------------- Worker --------------------

async fn worker_loop(worker: Rc<WorkerRouter>, mut receiver: mpsc::Receiver<RequestMessage>) {
    while let Some(request) = receiver.recv().await {
        let worker = Rc::clone(&worker);

        // Each request gets its own local task so requests can be processed
        // concurrently without requiring Uniroute futures to be Send.
        tokio::task::spawn_local(process_request(worker, request));
    }
}

async fn process_request(worker: Rc<WorkerRouter>, request: RequestMessage) {
    let RequestMessage {
        parts,
        body,
        response: mut response_tx,
    } = request;

    // ----- Request body stream
    let body_stream = stream::unfold(body, |mut receiver| async move {
        receiver.recv().await.map(|frame| {
            let frame = frame.map_err(|error| UnirouteError::Body(Box::new(error)));

            (frame, receiver)
        })
    });

    let payload: Payload = Box::pin(StreamBody::new(body_stream));

    // ----- Build Uniroute request
    let request = HttpRequest::new(
        parts,
        worker.shared_app_data(),
        worker.app_data(),
        HashMap::new(),
    );

    // ----- Execute request
    let result = tokio::select! {
        result = worker.handle(request, payload) => result,
        _ = response_tx.closed() => return,
    };

    // ----- Handle result
    let uniroute_response = match result {
        Ok(Some(response)) => response,
        Ok(None) => HttpResponse::NotFound().finish(),
        Err(error) => {
            let _ = response_tx.send(Err(io::Error::other(error)));
            return;
        }
    };

    // ----- Response body channel
    let (parts, mut body) = uniroute_response.into_inner().into_parts();

    let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

    // ----- Send response metadata
    if response_tx
        .send(Ok(ResponseMessage {
            parts,
            body: body_receiver,
        }))
        .is_err()
    {
        return;
    }

    // ----- Stream response body
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(io::Error::other);

        if body_sender.send(frame).await.is_err() {
            break;
        }
    }
}

// -------------------- Request Body --------------------

async fn pump_request_body(mut body: Body, sender: mpsc::Sender<BodyFrame>) {
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(io::Error::other);

        if sender.send(frame).await.is_err() {
            break;
        }
    }
}
