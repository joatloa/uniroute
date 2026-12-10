//! Axum integration.
//!
//! This adapter allows an Axum application to serve native Axum routes
//! alongside routes handled by a Uniroute [`Router`].
//!
//! Use [`serve`] to attach the Uniroute router to an Axum application,
//! and configure [`handler`] as the application's fallback handler.
//! Requests matched by native Axum routes are handled by Axum; requests
//! reaching the fallback are forwarded to Uniroute.
//!
//! Unlike adapters that need to buffer a non-`Send` incoming payload,
//! this adapter forwards Axum's request body stream directly.

use std::{collections::HashMap, io};

use axum::{
    Router as AxumRouter,
    body::Body,
    extract::Extension,
    http::{Request, Response, StatusCode},
};
use futures_util::StreamExt;
use http_body_util::StreamBody;
use tokio::net::TcpListener;

use crate::{
    HttpRequest, HttpResponse, Router, UnirouteError, request::RequestHead, types::Payload,
};

// -------------------- Server --------------------

/// Serves an Axum application alongside a Uniroute router.
///
/// The Uniroute router is added to the Axum application as an
/// [`Extension`]. The application should use [`handler`] as its fallback
/// for requests that should be processed by Uniroute.
///
/// Native Axum routes retain their normal routing precedence. Only
/// requests that reach the fallback handler are forwarded to Uniroute.
/// The supplied `app` must already register [`handler`] as its fallback;
/// this method layers the given Uniroute router as an [`Extension`] and then
/// starts serving on `listener`.
///
/// # Arguments
///
/// - `listener`: The Tokio TCP listener used by Axum.
/// - `app`: The Axum application containing native routes and a Uniroute
///   fallback.
/// - `router`: The Uniroute router used to process fallback requests.
///
/// # Example
///
/// ```ignore
/// use axum::{Router as AxumRouter, routing::get};
/// use tokio::net::TcpListener;
/// use uniroute::{Endpoint, Router, adapters::axum_adapter};
///
/// async fn native_handler() -> &'static str {
///     "Hello from Axum!"
/// }
///
/// let app = AxumRouter::new()
///     .route("/native", get(native_handler))
///     .fallback(axum_adapter::handler);
///
/// let router = Router::new()
///     .endpoint(
///         Endpoint::path("/uniroute")
///             .handler(|| async { "Hello from Uniroute!" })
///     )
///     .unwrap();
///
/// let listener = TcpListener::bind("127.0.0.1:8080").await?;
///
/// axum_adapter::serve(listener, app, router).await?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub async fn serve(listener: TcpListener, app: AxumRouter, router: Router) -> io::Result<()> {
    let app = app.layer(Extension(router));

    axum::serve(listener, app).await
}

// -------------------- Axum Handler --------------------

/// Forwards an Axum fallback request to Uniroute.
///
/// The Uniroute router is injected automatically by [`serve`].
///
/// The request's parts are transferred directly into [`HttpRequest`],
/// while the Axum body is adapted to Uniroute's [`Payload`] type.
///
/// If Uniroute does not match the request, an empty `404 Not Found`
/// response is returned. Errors during Uniroute request handling are
/// mapped to `500 Internal Server Error`.
///
/// The request body is forwarded as a stream rather than buffered by this
/// adapter. The peer address is not populated, so
/// [`HttpRequest::peer_addr`] returns `None` for requests handled here.
pub async fn handler(
    Extension(router): Extension<Router>,
    request: Request<Body>,
) -> Result<Response<Body>, StatusCode> {
    // ----- Request Parts
    let (parts, body) = request.into_parts();

    let head = RequestHead {
        method: parts.method,
        uri: parts.uri,
        version: parts.version,
        headers: parts.headers,
        peer_addr: None,
    };

    // ----- Request Body
    let payload: Payload = Box::pin(StreamBody::new(body.into_data_stream().map(|result| {
        result
            .map(http_body::Frame::data)
            .map_err(|error| UnirouteError::Extractor(Box::new(error)))
    })));

    // ----- Uniroute Request
    let request = HttpRequest::new(head, router.inner.app_data.clone(), HashMap::new());

    // ----- Handle Request
    let response = router
        .handle(request, payload)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // ----- Response
    match response {
        Some(response) => into_axum_response(response),
        None => Ok(Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::empty())
            .expect("valid response")),
    }
}

// -------------------- Response Conversion --------------------

/// Converts a Uniroute response into an Axum response.
///
/// The response status and headers are preserved, and the Uniroute body
/// is wrapped in Axum's [`Body`] type.
fn into_axum_response(response: HttpResponse) -> Result<Response<Body>, StatusCode> {
    let (parts, body) = response.into_http_parts();

    let body = Body::new(body);

    Ok(Response::from_parts(parts, body))
}
