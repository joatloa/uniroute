use actix_web::{
    HttpRequest as ActixHttpRequest, HttpResponse as ActixHttpResponse,
    error::ErrorInternalServerError, web,
};
use futures_util::StreamExt;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};

use crate::{
    HttpRequest, HttpResponse, Router,
    error::UnirouteError,
    types::{BoxBody, Payload},
};

// ----- Version Conversion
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
pub async fn handler(
    router: web::Data<Router>,
    request: ActixHttpRequest,
    payload: web::Payload,
) -> actix_web::Result<ActixHttpResponse> {
    let (parts, payload) = into_request(request, payload).map_err(ErrorInternalServerError)?;

    let request = HttpRequest::new(
        parts,
        router.extensions.clone(),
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
