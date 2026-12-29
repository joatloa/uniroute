use bytes::Bytes;
use http::{Response, StatusCode, header::CONTENT_LENGTH};
use http_body_util::{BodyExt, Full};

use crate::{HttpResponse, ToResponse, UnirouteError, types::BoxBody};

/// Converts any response type into Uniroute's boxed response type.
pub(crate) fn into_boxed_response<R>(response: R) -> HttpResponse<BoxBody>
where
    R: ToResponse,
{
    response
        .to_response()
        .map_body(|_, body| Box::pin(body) as BoxBody)
}

/// Creates an empty boxed response body.
pub(crate) fn empty_body() -> BoxBody {
    let body = Full::new(Bytes::new()).map_err(UnirouteError::from);
    Box::pin(body)
}

/// Drops the body, but keeps its length in the headers if it is known.
pub(crate) fn without_body(response: HttpResponse<BoxBody>) -> HttpResponse<BoxBody> {
    response.map_body(|parts, body| {
        let has_length = !parts.status.is_informational()
            && !matches!(
                parts.status,
                StatusCode::NO_CONTENT | StatusCode::NOT_MODIFIED
            );
        if let Some(length) = body.size_hint().exact().filter(|_| has_length) {
            parts
                .headers
                .entry(CONTENT_LENGTH)
                .or_insert_with(|| length.into());
        }

        empty_body()
    })
}

/// Creates an empty response with the supplied status.
pub(crate) fn empty_response(status: StatusCode) -> Response<BoxBody> {
    let mut response = Response::new(empty_body());
    *response.status_mut() = status;
    response
}
