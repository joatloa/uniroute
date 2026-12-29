//! Actix Web integration.
//!
//! Enable the `actix` Cargo feature to use this module.
//!
//! This adapter forwards requests handled by Actix to a [`Router`] and
//! converts the resulting Uniroute responses back into Actix responses.
//!
//! Register [`handler`] as an Actix service handler, typically through
//! `App::default_service`, and provide the router using [`web::Data`].
//!
//! # Request body handling
//!
//! Actix's incoming payload is not `Send`, but Uniroute's [`Payload`] has to be.
//! The adapter therefore reads the payload next to the router, in the same task,
//! and passes the chunks on as the body is read. A body that is never read is not
//! buffered, and the [router's limit](Router::body_limit) applies while reading.
//!
//! # Application data
//!
//! The router's application data is shared with each [`HttpRequest`].
//! Handlers can access registered values through the [`Data`](crate::extract::Data)
//! extractor.

use std::{
    future::{Future, poll_fn},
    pin::Pin,
    task::Poll,
};

use actix_web::{
    HttpRequest as ActixHttpRequest, HttpResponse as ActixHttpResponse,
    error::{ErrorInternalServerError, InternalError},
    web,
};
use bytes::Bytes;
use futures_util::{StreamExt, stream};
use http::uri::Scheme;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use tokio::sync::mpsc;

use crate::{
    ConnectionInfo, Extensions, HttpRequest, HttpResponse, Router,
    error::UnirouteError,
    request::RequestHead,
    types::{BoxBody, Payload},
};

// -------------------- Version Conversion --------------------

/// Converts an Actix HTTP version into the corresponding `http` crate version.
///
/// Versions supported by both libraries are mapped directly. Versions
/// without a corresponding mapping fall back to HTTP/1.1.
fn from_actix_version(version: actix_web::http::Version) -> http::Version {
    match version {
        actix_web::http::Version::HTTP_09 => http::Version::HTTP_09,
        actix_web::http::Version::HTTP_10 => http::Version::HTTP_10,
        actix_web::http::Version::HTTP_11 => http::Version::HTTP_11,
        actix_web::http::Version::HTTP_2 => http::Version::HTTP_2,
        _ => http::Version::HTTP_11,
    }
}

// -------------------- Request Conversion --------------------

/// Copies an Actix request's metadata into Uniroute's [`RequestHead`].
fn request_head(request: &ActixHttpRequest) -> crate::error::Result<RequestHead> {
    let method = http::Method::from_bytes(request.method().as_str().as_bytes())
        .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

    let uri = request
        .uri()
        .to_string()
        .parse::<http::Uri>()
        .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

    let mut headers = http::HeaderMap::new();

    for (name, value) in request.headers() {
        let name = http::header::HeaderName::from_bytes(name.as_str().as_bytes())
            .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

        let value = http::header::HeaderValue::from_bytes(value.as_bytes())
            .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

        headers.append(name, value);
    }

    Ok(RequestHead {
        method,
        uri,
        version: from_actix_version(request.version()),
        headers,
        peer_addr: request.peer_addr(),
    })
}

/// Describes the connection. Actix's own `connection_info` is not used, since it
/// trusts forwarding headers.
fn connection_info(request: &ActixHttpRequest) -> ConnectionInfo {
    let config = request.app_config();

    ConnectionInfo {
        scheme: Some(if config.secure() {
            Scheme::HTTPS
        } else {
            Scheme::HTTP
        }),
        local_addr: Some(config.local_addr()),
        peer_addr: request.peer_addr(),
    }
}

// -------------------- Request Body --------------------

/// Reads the Actix payload for as long as something receives it.
type Pump = Pin<Box<dyn Future<Output = ()>>>;

/// Splits an Actix payload into a `Send` body and the future that feeds it.
fn split_payload(payload: web::Payload) -> (Payload, Pump) {
    let (sender, receiver) = mpsc::channel::<Result<Bytes, UnirouteError>>(1);

    let pump = async move {
        let mut payload = payload.into_inner();
        // Waits for room first, so at most one chunk is read ahead.
        while let Ok(permit) = sender.reserve().await {
            match payload.next().await {
                Some(chunk) => {
                    permit.send(chunk.map_err(|error| UnirouteError::Body(Box::new(error))));
                }
                None => break,
            }
        }
    };
    let chunks = stream::unfold(receiver, |mut receiver| async move {
        let chunk = receiver.recv().await?;
        Some((chunk.map(Frame::data), receiver))
    });

    (Box::pin(StreamBody::new(chunks)), Box::pin(pump))
}

/// Polls the pump. It is dropped once it is done.
fn poll_pump(pump: &mut Option<Pump>, cx: &mut std::task::Context<'_>) {
    let is_done = pump
        .as_mut()
        .is_some_and(|running| running.as_mut().poll(cx).is_ready());
    if is_done {
        *pump = None;
    }
}

// -------------------- Response Conversion --------------------

/// Converts a Uniroute response into an Actix response.
///
/// The response status and headers are copied, and the Uniroute response
/// body is exposed to Actix as a streaming response body. The pump keeps running
/// with it, for responses that are produced while reading the request.
fn into_actix_response(
    response: HttpResponse<BoxBody>,
    is_head: bool,
    mut pump: Option<Pump>,
) -> actix_web::Result<ActixHttpResponse> {
    let (parts, body) = response.into_inner().into_parts();

    let status = actix_web::http::StatusCode::from_u16(parts.status.as_u16())
        .map_err(ErrorInternalServerError)?;

    let mut builder = ActixHttpResponse::build(status);

    for (name, value) in parts.headers.iter() {
        builder.append_header((name.as_str(), value.as_bytes()));
    }

    // Actix replaces the length of streamed bodies, unless it is told here.
    let length = parts
        .headers
        .get(http::header::CONTENT_LENGTH)
        .filter(|_| is_head)
        .and_then(|length| length.to_str().ok()?.parse().ok());
    if let Some(length) = length {
        builder.no_chunking(length);
    }

    let mut body = body
        .into_data_stream()
        .map(|chunk| chunk.map_err(ErrorInternalServerError));

    Ok(builder.streaming(stream::poll_fn(move |cx| {
        poll_pump(&mut pump, cx);
        body.poll_next_unpin(cx)
    })))
}

// -------------------- Errors --------------------

/// Answers with an empty `500 Internal Server Error`.
///
/// Actix middleware can still log the error, but the client does not see it.
fn internal_error(error: UnirouteError) -> actix_web::Error {
    InternalError::from_response(error, ActixHttpResponse::InternalServerError().finish()).into()
}

// -------------------- Actix Handler --------------------

/// Handles an incoming Actix request using a Uniroute router.
///
/// The router executes directly within the existing Actix request-handling
/// flow; the adapter does not create a separate Uniroute worker pool.
///
/// The router's application data is shared with the constructed
/// [`HttpRequest`] and can be accessed by handlers through
/// [`Data`](crate::extract::Data).
///
/// Register this function as an Actix service handler and provide the
/// router through [`web::Data`].
///
/// If Uniroute does not match the request, the handler returns an Actix
/// `404 Not Found` response. A matched path with an unsupported method is
/// returned as `405 Method Not Allowed` by the Uniroute router.
///
/// An error that the router does not handle becomes an empty
/// `500 Internal Server Error` response.
///
/// Actix's native routes are evaluated before its default service, so this
/// adapter normally receives only requests not handled by a native route.
///
/// # Example
///
/// ```ignore
/// use actix_web::{web, App, HttpServer};
/// use uniroute::{Endpoint, Router, Method, adapters::actix_adapter};
///
/// let router = Router::new()
///     .endpoint(
///         Endpoint::path("/hello")
///             .method(Method::GET)
///             .handler(|| async { "Hello from Uniroute!" })
///     )
///     .unwrap();
///
/// let router = web::Data::new(router);
///
/// HttpServer::new(move || {
///     App::new()
///         .app_data(router.clone())
///         .default_service(web::to(actix_adapter::handler))
/// })
/// .bind(("127.0.0.1", 8080))?
/// .run()
/// .await
/// ```
pub async fn handler(
    router: web::Data<Router>,
    request: ActixHttpRequest,
    payload: web::Payload,
) -> actix_web::Result<ActixHttpResponse> {
    let head = request_head(&request).map_err(internal_error)?;
    let is_head = head.method == http::Method::HEAD;
    let mut extensions = Extensions::new();
    extensions.insert(connection_info(&request));
    let request = HttpRequest::new(head, router.inner.app_data.clone(), extensions);

    let (payload, pump) = split_payload(payload);
    let mut pump = Some(pump);
    let mut response = std::pin::pin!(router.handle(request, payload));
    let response = poll_fn(|cx| -> Poll<_> {
        poll_pump(&mut pump, cx);
        response.as_mut().poll(cx)
    })
    .await
    .map_err(internal_error)?;

    match response {
        Some(response) => into_actix_response(response, is_head, pump),
        None => Ok(ActixHttpResponse::NotFound().finish()),
    }
}

// -------------------- Tests --------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_converted() {
        use actix_web::http::Version as Actix;

        for (version, expected) in [
            (Actix::HTTP_09, http::Version::HTTP_09),
            (Actix::HTTP_10, http::Version::HTTP_10),
            (Actix::HTTP_11, http::Version::HTTP_11),
            (Actix::HTTP_2, http::Version::HTTP_2),
            // Actix does not serve it.
            (Actix::HTTP_3, http::Version::HTTP_11),
        ] {
            assert_eq!(from_actix_version(version), expected);
        }
    }
}
