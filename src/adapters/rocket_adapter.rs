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
    sync::mpsc,
};

use crate::{
    Router,
    adapters::bridge::{self, BODY_CHANNEL_CAPACITY, BodyFrame, WorkerPool},
};

const BODY_BUFFER_SIZE: usize = 16 * 1024;
const RESPONSE_BUFFER_SIZE: usize = 64 * 1024;

// -------------------- Server --------------------

/// Launches Rocket with Uniroute as a fallback for unmatched requests.
///
/// Starts one Uniroute worker on a dedicated OS thread. This worker has
/// its own current-thread Tokio runtime and `LocalSet`, allowing Uniroute
/// handlers and middleware to use non-`Send` futures.
///
/// Rocket continues to use its own runtime and worker threads. Uniroute
/// workers do not share Rocket's runtime threads.
///
/// Use [`serve_with_workers`] to configure multiple Uniroute workers.
///
/// Native Rocket routes retain precedence over the Uniroute fallback routes.
pub async fn serve(rocket: Rocket<Build>, router: Router) -> Result<Rocket<Ignite>, rocket::Error> {
    serve_with_workers(rocket, router, 1).await
}

/// Launches Rocket with Uniroute as a fallback for unmatched requests,
/// using multiple Uniroute workers.
///
/// Each Uniroute worker runs on its own dedicated OS thread with its own
/// current-thread Tokio runtime, `LocalSet`, and worker-local application
/// data. This allows handlers and middleware to use non-`Send` futures.
///
/// Uniroute workers are independent of Rocket's runtime threads.
/// Configuring Rocket's worker count does not change the number of
/// Uniroute workers. The total number of execution threads therefore
/// includes both Rocket's runtime threads and the Uniroute worker threads.
///
/// Requests reaching the Uniroute fallback are distributed across workers
/// using round-robin scheduling. Native Rocket routes continue to be
/// handled directly by Rocket on its runtime.
///
/// Request bodies are read using Rocket's configured `bytes` data limit.
/// Configure this limit through Rocket's normal `limits.bytes` setting.
///
/// The worker count must be greater than zero.
pub async fn serve_with_workers(
    rocket: Rocket<Build>,
    router: Router,
    workers: usize,
) -> Result<Rocket<Ignite>, rocket::Error> {
    // ----- Worker Pool
    let pool =
        WorkerPool::new(router, workers).map_err(|error| rocket::error::ErrorKind::Io(error))?;

    // ----- Rocket Routes
    let rocket = rocket.mount("/", fallback_routes(pool.bridge()));

    // ----- Start Rocket
    let result = rocket.launch().await;

    // ----- Shutdown Workers
    pool.shutdown().await;

    result
}

// -------------------- Rocket Handler --------------------

#[derive(Clone)]
struct RocketHandler {
    bridge: bridge::Bridge,
}

impl RocketHandler {
    async fn handle_request<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        // ----- Request Parts
        let parts = match request_parts(request) {
            Ok(parts) => parts,
            Err(()) => return Outcome::Error(Status::BadRequest),
        };

        // ----- Request Body Channel
        let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

        // ----- Request Body
        let limit = request.limits().get("bytes").unwrap_or(Limits::BYTES);

        let body_stream = data.open(limit);
        let pump = pump_request_body(body_stream, body_sender);

        tokio::pin!(pump);

        // ----- Forward Request
        let response = self.bridge.send(parts, body_receiver);
        tokio::pin!(response);

        let response = tokio::select! {
            response = &mut response => response,
            _ = &mut pump => response.await,
        };

        let response = match response {
            Ok(response) => response,
            Err(_) => return Outcome::Error(Status::InternalServerError),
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
impl Handler for RocketHandler {
    async fn handle<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        self.handle_request(request, data).await
    }
}

// -------------------- Fallback Routes --------------------
fn fallback_routes(bridge: bridge::Bridge) -> Vec<Route> {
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
                RocketHandler {
                    bridge: bridge.clone(),
                },
            );

            route.rank = isize::MAX;
            route
        })
        .collect()
}

// -------------------- Request Conversion --------------------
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

// -------------------- Request Body --------------------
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

// -------------------- Response Body --------------------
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

// -------------------- Header Filtering --------------------
fn is_hop_by_hop_header(name: &HeaderName) -> bool {
    name == CONNECTION
        || name == CONTENT_LENGTH
        || name.as_str() == "keep-alive"
        || name == TE
        || name == TRAILER
        || name == TRANSFER_ENCODING
        || name == UPGRADE
}
