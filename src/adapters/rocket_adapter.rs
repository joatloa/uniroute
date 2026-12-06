//! Rocket integration.
//!
//! This adapter mounts Uniroute as a low-priority fallback for incoming
//! requests. Native Rocket routes retain precedence, while requests not
//! matched by those routes are forwarded to a Uniroute [`Router`].
//!
//! # Request body handling
//!
//! Rocket request data is read into an owned buffer before being passed
//! to Uniroute. This allows the resulting [`Payload`] to satisfy Uniroute's
//! `Send` requirement.
//!
//! # Response body handling
//!
//! Uniroute response bodies are copied into a Tokio duplex stream. Rocket
//! consumes the read half as its streamed response body, while a spawned
//! task writes body data into the other half.

use std::collections::HashMap;

use bytes::Bytes;
use futures_util::{StreamExt, stream};
use http::{
    HeaderName, HeaderValue, Method, Version,
    header::{CONNECTION, CONTENT_LENGTH, TE, TRAILER, TRANSFER_ENCODING, UPGRADE},
    request::Parts,
};
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use rocket::{
    Build, Data, Ignite, Request, Rocket,
    data::Limits,
    http::{Method as RocketMethod, Status},
    route::{Handler, Outcome, Route},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::{HttpRequest, Router, error::UnirouteError, types::Payload};

/// Capacity of the Tokio duplex buffer used to stream response bodies.
///
/// The writer task waits when the buffer is full, allowing Rocket to
/// consume the response body concurrently.
const RESPONSE_BUFFER_SIZE: usize = 64 * 1024;

// -------------------- Server --------------------

/// Launches Rocket with Uniroute as a fallback for unmatched requests.
///
/// The adapter mounts low-priority fallback routes for the supported HTTP
/// methods. Native Rocket routes retain precedence over these fallback
/// routes.
///
/// The returned value is Rocket's launched application.
///
/// # Example
///
/// ```ignore
/// use rocket::build;
/// use uniroute::{Endpoint, Router, adapters::rocket_adapter};
///
/// let router = Router::new()
///     .endpoint(
///         Endpoint::path("/hello")
///             .handler(|| async { "Hello from Uniroute!" })
///     )
///     .unwrap();
///
/// rocket_adapter::serve(build(), router).await?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub async fn serve(rocket: Rocket<Build>, router: Router) -> Result<Rocket<Ignite>, rocket::Error> {
    let rocket = rocket.mount("/", fallback_routes(router));

    rocket.launch().await
}

// -------------------- Rocket Handler --------------------

/// Rocket handler that forwards requests to a Uniroute router.
///
/// The handler is registered as a low-priority Rocket route by
/// [`fallback_routes`]. It converts Rocket request metadata and body data
/// into Uniroute types, executes the router, and converts the resulting
/// response back into a Rocket response.
#[derive(Clone)]
struct RocketHandler {
    router: Router,
}

impl RocketHandler {
    /// Processes a Rocket request using the configured Uniroute router.
    ///
    /// Request parsing or body-reading failures produce a `400 Bad Request`.
    /// If Uniroute does not match the request, the handler returns
    /// `404 Not Found`. Uniroute processing errors produce
    /// `500 Internal Server Error`.
    async fn handle_request<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        // ----- Request Parts
        let parts = match request_parts(request) {
            Ok(parts) => parts,
            Err(()) => return Outcome::Error(Status::BadRequest),
        };

        // ----- Request Body
        let limit = request.limits().get("bytes").unwrap_or(Limits::BYTES);

        let mut reader = data.open(limit);
        let mut bytes = Vec::new();

        if reader.read_to_end(&mut bytes).await.is_err() {
            return Outcome::Error(Status::BadRequest);
        }

        let payload: Payload = Box::pin(StreamBody::new(stream::once(async move {
            Ok::<_, UnirouteError>(Frame::data(Bytes::from(bytes)))
        })));

        // ----- Uniroute Request
        let request = HttpRequest::new(parts, self.router.inner.app_data.clone(), HashMap::new());

        // ----- Handle Request
        let response = match self.router.handle(request, payload).await {
            Ok(Some(response)) => response,
            Ok(None) => return Outcome::Error(Status::NotFound),
            Err(_) => return Outcome::Error(Status::InternalServerError),
        };

        // ----- Response Body
        let (parts, body) = response.into_parts();

        let (reader, writer) = tokio::io::duplex(RESPONSE_BUFFER_SIZE);

        tokio::spawn(pump_response_body(body, writer));

        // ----- Rocket Response
        let mut builder = rocket::Response::build();
        builder.status(Status::new(parts.status.as_u16()));

        for (name, value) in parts.headers.iter() {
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
    /// Handles a request received by this Rocket route.
    async fn handle<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        self.handle_request(request, data).await
    }
}

// -------------------- Fallback Routes --------------------

/// Creates low-priority Rocket routes that forward requests to Uniroute.
///
/// A fallback route is registered for each supported HTTP method. The
/// routes use the catch-all path `/<path..>` and the maximum route rank
/// so that matching native Rocket routes take precedence.
fn fallback_routes(router: Router) -> Vec<Route> {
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
                    router: router.clone(),
                },
            );

            route.rank = isize::MAX;
            route
        })
        .collect()
}

// -------------------- Request Conversion --------------------

/// Converts Rocket request metadata into `http::request::Parts`.
///
/// The request method, URI, and headers are copied into the corresponding
/// `http` crate types. Rocket does not expose the original HTTP version
/// through this conversion, so the resulting request uses HTTP/1.1.
///
/// Returns `Err(())` if the method, URI, or any header cannot be converted.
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

// -------------------- Response Body --------------------

/// Copies a Uniroute response body into the write half of a duplex stream.
///
/// The stream is consumed frame by frame. If the body produces an error
/// or the reader side is closed, copying stops.
async fn pump_response_body(body: crate::types::BoxBody, mut writer: DuplexStream) {
    let mut body = body.into_data_stream();

    while let Some(frame) = body.next().await {
        let Ok(data) = frame else {
            break;
        };

        if writer.write_all(&data).await.is_err() {
            break;
        }
    }
}

// -------------------- Header Filtering --------------------

/// Checks whether a header is hop-by-hop and should not be forwarded.
///
/// Hop-by-hop headers apply to a single connection rather than being
/// end-to-end response metadata. They are therefore omitted when building
/// the Rocket response.
fn is_hop_by_hop_header(name: &HeaderName) -> bool {
    name == CONNECTION
        || name == CONTENT_LENGTH
        || name.as_str() == "keep-alive"
        || name == TE
        || name == TRAILER
        || name == TRANSFER_ENCODING
        || name == UPGRADE
}
