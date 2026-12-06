use std::{collections::HashMap, rc::Rc, sync::Arc};

use actix_web::{
    HttpRequest as ActixHttpRequest, HttpResponse as ActixHttpResponse,
    error::ErrorInternalServerError, web,
};
use futures_util::StreamExt;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};

use crate::{
    Extensions, HttpRequest, HttpResponse, Router,
    error::UnirouteError,
    router::WorkerRouter,
    types::{BoxBody, Payload},
};

// ----- Version Conversion

/// Converts an Actix HTTP version into the corresponding `http` crate version.
///
/// HTTP versions supported by both libraries are mapped directly.
/// Versions without a corresponding mapping fall back to HTTP/1.1.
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
/// The request method, URI, HTTP version, and headers are copied into
/// an `http::request::Parts` value. The incoming Actix payload is converted
/// into a streaming [`Payload`].
///
/// Payload chunks are wrapped as HTTP body data frames. Errors produced
/// by the Actix payload stream are converted into [`UnirouteError::Body`].
///
/// Returns an error if the request method, URI, or headers cannot be
/// represented by the corresponding `http` crate types.
fn into_request(
    request: ActixHttpRequest,
    payload: web::Payload,
) -> crate::error::Result<(http::request::Parts, Payload)> {
    let method = http::Method::from_bytes(request.method().as_str().as_bytes())
        .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

    let uri = request
        .uri()
        .to_string()
        .parse::<http::Uri>()
        .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

    let mut builder = http::Request::builder()
        .method(method)
        .uri(uri)
        .version(from_actix_version(request.version()));

    for (name, value) in request.headers() {
        let name = http::header::HeaderName::from_bytes(name.as_str().as_bytes())
            .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

        let value = http::header::HeaderValue::from_bytes(value.as_bytes())
            .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

        builder
            .headers_mut()
            .expect("request builder is valid")
            .append(name, value);
    }

    let (parts, _) = builder.body(())?.into_parts();

    let payload = payload.into_inner().map(|chunk| {
        chunk
            .map(Frame::data)
            .map_err(|err| UnirouteError::Body(Box::new(err)))
    });

    Ok((parts, Box::pin(StreamBody::new(payload))))
}

// ----- Response Conversion

/// Converts a Uniroute response into an Actix response.
///
/// The status code and headers are copied to the Actix response builder.
/// The Uniroute response body is converted into a data stream that Actix
/// can send to the client.
///
/// Errors produced while streaming the response body are converted into
/// Actix internal server errors.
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

/// Handles an incoming Actix request using a worker-local Uniroute router.
///
/// This function acts as the entry point between Actix Web and Uniroute:
///
/// 1. Converts the Actix request and payload into Uniroute types.
/// 2. Constructs an [`HttpRequest`] using the worker's application data.
/// 3. Passes the request through [`WorkerRouter::handle`].
/// 4. Converts the Uniroute response back into an Actix response.
///
/// Errors during request conversion, Uniroute request processing, or
/// response conversion are mapped to Actix internal server errors.
///
/// Register this function as an Actix service handler and provide a
/// [`WorkerRouter`] through [`web::Data`].
///
/// # Example
///
/// ```ignore
/// use actix_web::{web, App, HttpServer};
/// use uniroute::{Endpoint, Router, Method, adapters::actix};
///
/// let router = Router::new()
///     .endpoint(
///         Endpoint::path("/hello")
///             .method(Method::GET)
///             .handler(|| async { "Hello from Uniroute!" })
///     )
///     .unwrap();
///
/// HttpServer::new(move || {
///     let worker = web::Data::new(router.worker());
///
///     App::new()
///         .app_data(worker)
///         .default_service(web::to(actix::handler))
/// })
/// .bind(("127.0.0.1", 8080))?
/// .run()
/// .await
/// ```
pub async fn handler(
    router: web::Data<WorkerRouter>,
    request: ActixHttpRequest,
    payload: web::Payload,
) -> actix_web::Result<ActixHttpResponse> {
    let (parts, payload) = into_request(request, payload).map_err(ErrorInternalServerError)?;

    let request = HttpRequest::new(
        parts,
        router.shared_app_data(),
        router.app_data(),
        std::collections::HashMap::new(),
    );

    match router
        .handle(request, payload)
        .await
        .map_err(ErrorInternalServerError)?
    {
        Some(response) => into_actix_response(response),
        None => Ok(ActixHttpResponse::NotFound().finish()),
    }
}

/// Handles an incoming Actix request using the router directly.
///
/// This handler is intended for routers configured with
/// [`Router::disable_workers`]. It executes on the existing Actix worker
/// thread and does not initialize a `WorkerRouter`.
///
/// Shared application data remains available through `SharedData<T>`.
/// Worker-local application data is not available.
pub async fn direct_handler(
    router: web::Data<Router>,
    request: ActixHttpRequest,
    payload: web::Payload,
) -> actix_web::Result<ActixHttpResponse> {
    if !router.inner.workers_enabled {
        return Err(ErrorInternalServerError(
            UnirouteError::WorkerExecutionDisabled,
        ));
    }

    let (parts, payload) = into_request(request, payload).map_err(ErrorInternalServerError)?;

    let request = HttpRequest::new(
        parts,
        Arc::clone(&router.inner.shared_app_data),
        Rc::new(Extensions::new()),
        HashMap::new(),
    );

    match router
        .handle(request, payload)
        .await
        .map_err(ErrorInternalServerError)?
    {
        Some(response) => into_actix_response(response),
        None => Ok(ActixHttpResponse::NotFound().finish()),
    }
}
