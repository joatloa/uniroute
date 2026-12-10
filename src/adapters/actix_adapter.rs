//! Actix Web integration.
//!
//! This adapter forwards requests handled by Actix to a [`Router`] and
//! converts the resulting Uniroute responses back into Actix responses.
//!
//! Register [`handler`] as an Actix service handler, typically through
//! `App::default_service`, and provide the router using [`web::Data`].
//!
//! # Request body handling
//!
//! Actix's incoming payload is not `Send`. The adapter therefore reads the
//! entire payload into an owned buffer before constructing Uniroute's `Send`-
//! compatible [`Payload`]. This means the body is buffered in memory before
//! Uniroute middleware and extractors run; apply request-size limits at the
//! Actix/server boundary when accepting potentially large bodies.
//!
//! # Application data
//!
//! The router's application data is shared with each [`HttpRequest`].
//! Handlers can access registered values through the [`Data`](crate::extract::Data)
//! extractor.

use std::collections::HashMap;

use actix_web::{
    HttpRequest as ActixHttpRequest, HttpResponse as ActixHttpResponse,
    error::ErrorInternalServerError, web,
};
use bytes::BytesMut;
use futures_util::{StreamExt, stream};
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};

use crate::{
    HttpRequest, HttpResponse, Router,
    error::UnirouteError,
    request::RequestHead,
    types::{BoxBody, Payload},
};

// ----- Version Conversion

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

// ----- Request Conversion

/// Converts an Actix request and payload into Uniroute request components.
///
/// Request metadata is copied into Uniroute's [`RequestHead`]. The incoming
/// payload is fully consumed and buffered so the resulting Uniroute
/// [`Payload`] satisfies its `Send` requirement.
async fn into_request(
    request: ActixHttpRequest,
    payload: web::Payload,
) -> crate::error::Result<(RequestHead, Payload)> {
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

    let head = RequestHead {
        method,
        uri,
        version: from_actix_version(request.version()),
        headers,
        peer_addr: request.peer_addr(),
    };

    // Actix's payload is not Send, so consume it before creating
    // Uniroute's Send-compatible payload.
    let mut actix_payload = payload.into_inner();
    let mut body = BytesMut::new();

    while let Some(chunk) = actix_payload.next().await {
        let chunk = chunk.map_err(|err| UnirouteError::Body(Box::new(err)))?;
        body.extend_from_slice(&chunk);
    }

    let body = body.freeze();

    let payload: Payload = Box::pin(StreamBody::new(stream::once(async move {
        Ok::<_, UnirouteError>(Frame::data(body))
    })));

    Ok((head, payload))
}

// ----- Response Conversion

/// Converts a Uniroute response into an Actix response.
///
/// The response status and headers are copied, and the Uniroute response
/// body is exposed to Actix as a streaming response body.
fn into_actix_response(response: HttpResponse<BoxBody>) -> actix_web::Result<ActixHttpResponse> {
    let (parts, body) = response.into_inner().into_parts();

    let status = actix_web::http::StatusCode::from_u16(parts.status.as_u16())
        .map_err(ErrorInternalServerError)?;

    let mut builder = ActixHttpResponse::build(status);

    for (name, value) in parts.headers.iter() {
        builder.append_header((name.as_str(), value.as_bytes()));
    }

    let stream = body
        .into_data_stream()
        .map(|chunk| chunk.map_err(ErrorInternalServerError));

    Ok(builder.streaming(stream))
}

// ----- Actix Handler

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
/// Actix's native routes are evaluated before its default service, so this
/// adapter normally receives only requests not handled by a native route.
/// The request body is fully buffered before dispatch because Actix's
/// payload type is not `Send`.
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
    let (parts, payload) = into_request(request, payload)
        .await
        .map_err(ErrorInternalServerError)?;

    let request = HttpRequest::new(parts, router.inner.app_data.clone(), HashMap::new());

    match router
        .handle(request, payload)
        .await
        .map_err(ErrorInternalServerError)?
    {
        Some(response) => into_actix_response(response),
        None => Ok(ActixHttpResponse::NotFound().finish()),
    }
}
