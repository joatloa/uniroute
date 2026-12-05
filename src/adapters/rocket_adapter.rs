use std::thread;

use bytes::Bytes;
use http::{
    HeaderName, HeaderValue, Method, Version,
    header::{CONNECTION, CONTENT_LENGTH, TE, TRAILER, TRANSFER_ENCODING, UPGRADE},
    request::Parts,
};
use http_body::Frame;
use rocket::{
    Build, Data, Ignite, Request, Rocket,
    data::Limits,
    http::{Method as RocketMethod, Status},
    route::{Handler, Outcome, Route},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt, DuplexStream},
    runtime::Builder,
    sync::{mpsc, oneshot},
    task::LocalSet,
};

use crate::{
    Router,
    adapters::bridge::{
        self, BODY_CHANNEL_CAPACITY, BodyFrame, REQUEST_QUEUE_CAPACITY, RequestMessage,
    },
};

const BODY_BUFFER_SIZE: usize = 16 * 1024;
const RESPONSE_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Clone)]
struct BridgeHandler {
    sender: mpsc::Sender<RequestMessage>,
}

// -------------------- Server

/// Launches Rocket with Uniroute as a fallback for unmatched requests.
///
/// Native Rocket routes retain precedence over the Uniroute fallback routes.
/// Uniroute request processing runs on a dedicated local worker thread,
/// allowing handlers and middleware to use non-`Send` futures and
/// worker-local application data.
///
/// Request bodies are read using Rocket's configured `bytes` data limit.
/// Configure this limit through Rocket's normal `limits.bytes` setting.
pub async fn serve(rocket: Rocket<Build>, router: Router) -> Result<Rocket<Ignite>, rocket::Error> {
    // ----- Channels
    let (sender, receiver) = mpsc::channel(REQUEST_QUEUE_CAPACITY);
    let (shutdown_sender, shutdown_receiver) = oneshot::channel();

    // ----- Rocket Routes
    let rocket = rocket.mount("/", fallback_routes(sender));

    // ----- Uniroute Worker
    let worker_thread = thread::spawn(move || {
        let runtime = Builder::new_current_thread()
            .build()
            .expect("failed to create Uniroute worker runtime");

        let worker = std::rc::Rc::new(router.worker());
        let local = LocalSet::new();

        local.block_on(
            &runtime,
            bridge::worker_loop(worker, receiver, Some(shutdown_receiver)),
        );
    });

    // ----- Start Rocket
    let result = rocket.launch().await;

    // ----- Shutdown Worker
    let _ = shutdown_sender.send(());

    let _ = tokio::task::spawn_blocking(move || {
        let _ = worker_thread.join();
    })
    .await;

    result
}

// -------------------- Rocket Handler

impl BridgeHandler {
    async fn handle_request<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        // ----- Request Parts
        let parts = match request_parts(request) {
            Ok(parts) => parts,
            Err(()) => return Outcome::Error(Status::BadRequest),
        };

        // ----- Request Body Channel
        let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

        // ----- Response Channel
        let (response_sender, response_receiver) = oneshot::channel();

        // ----- Forward Request
        let incoming = RequestMessage {
            parts,
            body: body_receiver,
            response: response_sender,
        };

        if self.sender.send(incoming).await.is_err() {
            return Outcome::Error(Status::ServiceUnavailable);
        }

        // ----- Request Body
        let limit = request.limits().get("bytes").unwrap_or(Limits::BYTES);

        let body_stream = data.open(limit);
        let pump = pump_request_body(body_stream, body_sender);

        tokio::pin!(pump);
        tokio::pin!(response_receiver);

        let response = tokio::select! {
            response = &mut response_receiver => response,
            _ = &mut pump => response_receiver.await,
        };

        let response = match response {
            Ok(Ok(response)) => response,
            Ok(Err(_)) | Err(_) => {
                return Outcome::Error(Status::InternalServerError);
            }
        };

        // ----- Response Body
        let (writer, reader) = tokio::io::duplex(RESPONSE_BUFFER_SIZE);

        tokio::spawn(pump_response_body(response.body, writer));

        // ----- Rocket Response
        let mut builder = rocket::Response::build();
        builder.status(Status::new(response.parts.status.as_u16()));

        for (name, value) in response.parts.headers.iter() {
            if is_hop_by_hop_header(name) {
                continue;
            }

            if let Ok(value) = value.to_str() {
                builder.raw_header_adjoin(name.to_string(), value.to_owned());
            }
        }

        builder.streamed_body(reader);

        Outcome::Success(builder.finalize())
    }
}

#[rocket::async_trait]
impl Handler for BridgeHandler {
    async fn handle<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        self.handle_request(request, data).await
    }
}

// -------------------- Fallback Routes

fn fallback_routes(sender: mpsc::Sender<RequestMessage>) -> Vec<Route> {
    let methods = [
        RocketMethod::Get,
        RocketMethod::Post,
        RocketMethod::Put,
        RocketMethod::Delete,
        RocketMethod::Patch,
        RocketMethod::Head,
        RocketMethod::Options,
        RocketMethod::Trace,
        RocketMethod::Connect,
    ];

    methods
        .into_iter()
        .map(|method| {
            let mut route = Route::new(
                method,
                "/<path..>",
                BridgeHandler {
                    sender: sender.clone(),
                },
            );

            route.rank = isize::MAX;
            route
        })
        .collect()
}

// -------------------- Request Conversion

fn request_parts(request: &Request<'_>) -> Result<Parts, ()> {
    let method = Method::from_bytes(request.method().as_str().as_bytes()).map_err(|_| ())?;

    let uri: http::Uri = request.uri().to_string().parse().map_err(|_| ())?;

    let builder = http::Request::builder()
        .method(method)
        .uri(uri)
        .version(Version::HTTP_11);

    let (mut parts, ()) = builder.body(()).map_err(|_| ())?.into_parts();

    for header in request.headers().iter() {
        let name = HeaderName::from_bytes(header.name().as_str().as_bytes()).map_err(|_| ())?;

        let value = HeaderValue::from_str(header.value()).map_err(|_| ())?;

        parts.headers.append(name, value);
    }

    Ok(parts)
}

// -------------------- Request Body

async fn pump_request_body<R>(reader: R, sender: mpsc::Sender<BodyFrame>)
where
    R: AsyncRead,
{
    let mut reader = Box::pin(reader);
    let mut buffer = vec![0; BODY_BUFFER_SIZE];

    loop {
        match reader.read(&mut buffer).await {
            Ok(0) => return,

            Ok(read) => {
                let frame = Ok(Frame::data(Bytes::copy_from_slice(&buffer[..read])));

                if sender.send(frame).await.is_err() {
                    return;
                }
            }

            Err(error) => {
                let _ = sender.send(Err(error)).await;
                return;
            }
        }
    }
}

// -------------------- Response Body

async fn pump_response_body(mut receiver: mpsc::Receiver<BodyFrame>, mut writer: DuplexStream) {
    while let Some(frame) = receiver.recv().await {
        let Ok(frame) = frame else {
            break;
        };

        let Ok(data) = frame.into_data() else {
            continue;
        };

        if writer.write_all(&data).await.is_err() {
            break;
        }
    }
}

// -------------------- Header Filtering

fn is_hop_by_hop_header(name: &HeaderName) -> bool {
    name == CONNECTION
        || name == CONTENT_LENGTH
        || name.as_str() == "keep-alive"
        || name == TE
        || name == TRAILER
        || name == TRANSFER_ENCODING
        || name == UPGRADE
}
