use std::{collections::HashMap, io, rc::Rc};

use bytes::Bytes;
use futures_util::stream;
use http::request::Parts;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use tokio::sync::{mpsc, oneshot};

use crate::{
    HttpRequest, HttpResponse, error::UnirouteError, router::WorkerRouter, types::Payload,
};

pub(crate) const REQUEST_QUEUE_CAPACITY: usize = 32;
pub(crate) const BODY_CHANNEL_CAPACITY: usize = 8;

pub(crate) type BodyFrame = Result<Frame<Bytes>, io::Error>;

pub(crate) struct RequestMessage {
    pub(crate) parts: Parts,
    pub(crate) body: mpsc::Receiver<BodyFrame>,
    pub(crate) response: oneshot::Sender<io::Result<ResponseMessage>>,
}

pub(crate) struct ResponseMessage {
    pub(crate) parts: http::response::Parts,
    pub(crate) body: mpsc::Receiver<BodyFrame>,
}

// -------------------- Request Processing

pub(crate) async fn process_request(worker: Rc<WorkerRouter>, request: RequestMessage) {
    let RequestMessage {
        parts,
        body,
        mut response,
    } = request;

    // ----- Request Body
    let body_stream = stream::unfold(body, |mut receiver| async move {
        receiver.recv().await.map(|frame| {
            let frame = frame.map_err(|error| UnirouteError::Body(Box::new(error)));

            (frame, receiver)
        })
    });

    let payload: Payload = Box::pin(StreamBody::new(body_stream));

    // ----- Build Request
    let request = HttpRequest::new(
        parts,
        worker.shared_app_data(),
        worker.app_data(),
        HashMap::new(),
    );

    // ----- Execute Request
    let result = tokio::select! {
        result = worker.handle(request, payload) => result,
        _ = response.closed() => return,
    };

    let uniroute_response = match result {
        Ok(Some(response)) => response,
        Ok(None) => HttpResponse::NotFound().finish(),
        Err(error) => {
            let _ = response.send(Err(io::Error::other(error)));
            return;
        }
    };

    // ----- Response Body
    let (parts, mut body) = uniroute_response.into_inner().into_parts();
    let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

    // ----- Send Response
    if response
        .send(Ok(ResponseMessage {
            parts,
            body: body_receiver,
        }))
        .is_err()
    {
        return;
    }

    // ----- Stream Response
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(io::Error::other);

        if body_sender.send(frame).await.is_err() {
            break;
        }
    }
}

// -------------------- Worker

pub(crate) async fn worker_loop(
    worker: Rc<WorkerRouter>,
    mut receiver: mpsc::Receiver<RequestMessage>,
    shutdown: Option<oneshot::Receiver<()>>,
) {
    let mut tasks = tokio::task::JoinSet::new();
    let mut shutdown = shutdown;

    loop {
        tokio::select! {
            _ = async {
                match shutdown.as_mut() {
                    Some(shutdown) => {
                        let _ = shutdown.await;
                    }
                    None => std::future::pending().await,
                }
            } => {
                receiver.close();

                while let Some(request) = receiver.recv().await {
                    tasks.spawn_local(
                        process_request(Rc::clone(&worker), request)
                    );
                }

                break;
            }

            Some(request) = receiver.recv() => {
                tasks.spawn_local(
                    process_request(Rc::clone(&worker), request)
                );
            }

            Some(_) = tasks.join_next(), if !tasks.is_empty() => {}

            else => break,
        }
    }

    // ----- Finish Active Requests
    while tasks.join_next().await.is_some() {}
}
