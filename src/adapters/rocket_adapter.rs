//! Rocket integration.
//!
//! Enable the `rocket` Cargo feature to use this module.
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
//! Rocket streams the Uniroute response body. Hop-by-hop headers,
//! `Content-Length` (the body is streamed), and header values that cannot be
//! represented as UTF-8 strings are omitted during conversion. If the body
//! fails, Rocket aborts the response, so that the client does not mistake it
//! for a complete one.

use std::{
    io,
    net::SocketAddr,
    pin::Pin,
    task::{Context, Poll, ready},
};

use bytes::Bytes;
use futures_util::stream;
use http::{
    HeaderName, HeaderValue, Method,
    header::{CONNECTION, CONTENT_LENGTH, TE, TRAILER, TRANSFER_ENCODING, UPGRADE},
    uri::Scheme,
};
use http_body::Frame;
use http_body_util::StreamBody;
use rocket::{
    Build, Data, Ignite, Request, Rocket,
    data::Limits,
    http::{Method as RocketMethod, Status},
    route::{Handler, Outcome, Route},
};
use tokio::io::{AsyncRead, ReadBuf};

use crate::{
    ConnectionInfo, Extensions, HttpRequest, PayloadTooLarge, Router,
    error::UnirouteError,
    request::RequestHead,
    types::{BoxBody, Payload},
};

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
#[allow(clippy::result_large_err, reason = "the error is Rocket's")]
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

        // ----- Rocket Response
        let (parts, body) = response.into_http_parts();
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

        builder.streamed_body(BodyReader {
            body,
            chunk: Bytes::new(),
        });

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

/// Lets Rocket read a Uniroute response body, including its errors.
struct BodyReader {
    body: BoxBody,

    /// What is left of the last chunk.
    chunk: Bytes,
}

impl AsyncRead for BodyReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        // ----- Next chunk
        // Reading nothing means the end, so empty chunks and trailers are skipped.
        while self.chunk.is_empty() {
            match ready!(self.body.as_mut().poll_frame(cx)) {
                Some(Ok(frame)) => self.chunk = frame.into_data().unwrap_or_default(),
                Some(Err(error)) => return Poll::Ready(Err(io::Error::other(error))),
                None => return Poll::Ready(Ok(())),
            }
        }

        // ----- Copy chunk
        let length = self.chunk.len().min(buffer.remaining());
        buffer.put_slice(&self.chunk.split_to(length));

        Poll::Ready(Ok(()))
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
