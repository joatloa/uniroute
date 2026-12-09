use bytes::Bytes;
use http::{Response, StatusCode};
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

/// Creates an empty response with the supplied status.
pub(crate) fn empty_response(status: StatusCode) -> Response<BoxBody> {
    let mut response = Response::new(empty_body());
    *response.status_mut() = status;
    response
}
