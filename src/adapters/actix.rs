use actix_web::{HttpRequest, HttpResponse, error::ErrorInternalServerError, web};
use bytes::Bytes;
use futures_util::StreamExt;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};

use crate::{BoxBody, BoxError, Payload, Router};

// ----- HTTP Version Conversion

fn from_actix_version(version: actix_web::http::Version) -> http::Version {
    match version {
        actix_web::http::Version::HTTP_09 => http::Version::HTTP_09,
        actix_web::http::Version::HTTP_10 => http::Version::HTTP_10,
        actix_web::http::Version::HTTP_11 => http::Version::HTTP_11,
        actix_web::http::Version::HTTP_2 => http::Version::HTTP_2,
        _ => http::Version::HTTP_11,
    }
}

// ----- Request Payload Conversion

fn into_payload(payload: web::Payload) -> Payload {
    let stream = payload.into_inner().map(|chunk| {
        chunk
            .map(Frame::data)
            .map_err(|err| Box::new(std::io::Error::other(err.to_string())) as BoxError)
    });

    Box::pin(StreamBody::new(stream))
}

// ----- Actix Request -> Uniroute Request

fn into_request(
    request: HttpRequest,
    payload: web::Payload,
) -> Result<http::Request<Payload>, BoxError> {
    let method = http::Method::from_bytes(request.method().as_str().as_bytes())?;

    let uri: http::Uri = request.uri().to_string().parse()?;

    let version = from_actix_version(request.version());

    let mut builder = http::Request::builder()
        .method(method)
        .uri(uri)
        .version(version);

    // Convert headers between http 0.2 and http 1.x.
    for (name, value) in request.headers().iter() {
        let name = http::header::HeaderName::from_bytes(name.as_str().as_bytes())?;

        let value = http::header::HeaderValue::from_bytes(value.as_bytes())?;

        builder
            .headers_mut()
            .expect("valid request builder")
            .append(name, value);
    }

    Ok(builder.body(into_payload(payload))?)
}

// ----- Uniroute Response -> Actix Response

fn into_actix_response(response: http::Response<BoxBody>) -> actix_web::Result<HttpResponse> {
    let (parts, body) = response.into_parts();

    let status = actix_web::http::StatusCode::from_u16(parts.status.as_u16())
        .map_err(ErrorInternalServerError)?;

    let mut builder = HttpResponse::build(status);

    // Preserve duplicate headers too.
    for (name, value) in parts.headers.iter() {
        let name = actix_web::http::header::HeaderName::from_bytes(name.as_str().as_bytes())
            .map_err(ErrorInternalServerError)?;

        let value = actix_web::http::header::HeaderValue::from_bytes(value.as_bytes())
            .map_err(ErrorInternalServerError)?;

        builder.append_header((name, value));
    }

    // Stream the response body instead of buffering it.
    let stream = body
        .into_data_stream()
        .map(|chunk| chunk.map_err(ErrorInternalServerError));

    Ok(builder.streaming(stream))
}

// ----- Actix Handler

pub async fn handler(
    router: web::Data<Router>,
    request: HttpRequest,
    payload: web::Payload,
) -> actix_web::Result<HttpResponse> {
    let request = into_request(request, payload).map_err(ErrorInternalServerError)?;

    let response = router
        .handle(request)
        .await
        .map_err(ErrorInternalServerError)?;

    match response {
        Some(response) => into_actix_response(response),

        None => Ok(HttpResponse::NotFound().finish()),
    }
}
