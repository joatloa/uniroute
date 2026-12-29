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
//! `Send` requirement. The read is bounded by Rocket's `limits.bytes` limit,
//! so configure that limit for the largest request body your API should accept.
//! Rocket's default is only 8 KiB. A handler that reads a larger body gets the
//! same error as for the [router's limit](Router::body_limit), which applies too.
//!
//! # Response body handling
//!
//! Uniroute response bodies are copied into a Tokio duplex stream. Rocket
//! consumes the read half as its streamed response body, while a spawned
//! task writes body data into the other half. Hop-by-hop headers,
//! `Content-Length` (the body is streamed), and header values that cannot be
//! represented as UTF-8 strings are omitted during conversion. If the
//! Uniroute body stream fails, copying stops; the adapter cannot replace the
//! response with a new status after streaming has begun.

use std::net::SocketAddr;

use futures_util::{StreamExt, stream};
use http::{
    HeaderName, HeaderValue, Method,
    header::{CONNECTION, CONTENT_LENGTH, TE, TRAILER, TRANSFER_ENCODING, UPGRADE},
    uri::Scheme,
};
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use rocket::{
    Build, Data, Ignite, Request, Rocket,
    data::Limits,
    http::{Method as RocketMethod, Status},
    route::{Handler, Outcome, Route},
};
use tokio::io::{AsyncWriteExt, DuplexStream};

use crate::{
    ConnectionInfo, Extensions, HttpRequest, PayloadTooLarge, Router, error::UnirouteError,
    request::RequestHead, types::Payload,
};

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
/// routes. The fallback covers `GET`, `POST`, `PUT`, `DELETE`, `PATCH`,
/// `HEAD`, `OPTIONS`, `TRACE`, and `CONNECT`; other methods are not registered
/// by this adapter.
///
/// Rocket request bodies are read up to the configured `limits.bytes` limit.
/// The adapter represents the request version as HTTP/1.1. It omits
/// hop-by-hop response headers, `Content-Length` because the response body
/// is streamed, and response header values that are not valid UTF-8. If the
/// response body stream fails, copying stops and the failure cannot be
/// converted into a different HTTP status.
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
        // ----- Request Head
        let head = match request_head(request) {
            Ok(head) => head,
            Err(()) => return Outcome::Error(Status::BadRequest),
        };

        // ----- Request Body
        let limit = request.limits().get("bytes").unwrap_or(Limits::BYTES);

        let Ok(bytes) = data.open(limit).into_bytes().await else {
            return Outcome::Error(Status::BadRequest);
        };

        // Rocket cuts the body off at its limit, which must not go unnoticed.
        let truncated = (!bytes.is_complete()).then(|| {
            Err(UnirouteError::Extractor(Box::new(PayloadTooLarge::new(
                usize::try_from(limit.as_u64()).unwrap_or(usize::MAX),
            ))))
        });
        let frames = [Ok(Frame::data(bytes.into_inner().into()))]
            .into_iter()
            .chain(truncated);
        let payload: Payload = Box::pin(StreamBody::new(stream::iter(frames)));

        // ----- Uniroute Request
        let mut extensions = Extensions::new();
        extensions.insert(connection_info(request));
        let request = HttpRequest::new(head, self.router.inner.app_data.clone(), extensions);

        // ----- Handle Request
        let response = match self.router.handle(request, payload).await {
            Ok(Some(response)) => response,
            Ok(None) => return Outcome::Error(Status::NotFound),
            Err(_) => return Outcome::Error(Status::InternalServerError),
        };

        // ----- Response Body
        let (parts, body) = response.into_http_parts();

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

/// Converts Rocket request metadata into a Uniroute [`RequestHead`].
///
/// The request method, URI, and headers are copied into Uniroute's
/// request head. Rocket does not expose the original HTTP version
/// through this conversion, so HTTP/1.1 is assumed.
///
/// Returns `Err(())` if the method, URI, or any header cannot be converted.
fn request_head(request: &Request<'_>) -> Result<RequestHead, ()> {
    let method = Method::from_bytes(request.method().as_str().as_bytes()).map_err(|_| ())?;

    let uri = request.uri().to_string().parse().map_err(|_| ())?;

    let mut headers = http::HeaderMap::new();

    for header in request.headers().iter() {
        let name = HeaderName::from_bytes(header.name().as_str().as_bytes()).map_err(|_| ())?;

        let value = HeaderValue::from_str(header.value()).map_err(|_| ())?;

        headers.append(name, value);
    }

    Ok(RequestHead {
        method,
        uri,
        version: http::Version::HTTP_11,
        headers,
        peer_addr: request.remote(),
    })
}

/// Describes the connection as far as Rocket exposes it.
fn connection_info(request: &Request<'_>) -> ConnectionInfo {
    let config = request.rocket().config();

    ConnectionInfo {
        scheme: Some(if config.tls_enabled() {
            Scheme::HTTPS
        } else {
            Scheme::HTTP
        }),
        local_addr: Some(SocketAddr::new(config.address, config.port)),
        peer_addr: request.remote(),
    }
}

// -------------------- Response Body --------------------

/// Copies a Uniroute response body into the write half of a duplex stream.
///
/// The stream is consumed frame by frame. If the body produces an error
/// or the reader side is closed, copying stops. Body errors are not surfaced
/// as a new HTTP response because Rocket's response has already been
/// constructed for streaming.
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
