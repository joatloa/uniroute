use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::HttpResponse;
use crate::error::UnirouteError;
use crate::request::HttpRequest;
use crate::types::{BoxBody, Payload};

/// A boxed future returned by an asynchronous hook handler.
///
/// The future resolves to either the hook's output or a [`UnirouteError`].
pub(crate) type HookFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, UnirouteError>> + 'a>>;

// -------------------- On Request --------------------

/// The outcome of an on-request hook.
///
/// An on-request hook can either continue request processing with a possibly
/// modified request and payload, or stop processing early by providing a
/// response.
pub enum OnRequest {
    /// Continue processing with the supplied request and payload.
    Request {
        /// The request to pass to the next processing stage.
        request: HttpRequest,

        /// The request body payload to pass to the next processing stage.
        payload: Payload,
    },

    /// Stop request processing and return this response.
    ///
    /// This allows an on-request hook to short-circuit the normal request
    /// handling flow.
    Response(HttpResponse<BoxBody>),
}

/// An asynchronous handler for incoming requests.
///
/// The handler receives the request and its payload, and returns a future
/// resolving to an [`OnRequest`] outcome. It can modify the request or
/// payload before allowing processing to continue, or return a response
/// to short-circuit the request.
///
/// The handler must be `Send + Sync` so it can be shared safely.
pub type OnRequestHandler =
    Arc<dyn Fn(HttpRequest, Payload) -> HookFuture<'static, OnRequest> + Send + Sync>;

// -------------------- On Response --------------------

/// An asynchronous handler for outgoing responses.
///
/// The handler receives the response and the request that produced it.
/// It returns a future resolving to the response that should continue
/// through the response pipeline.
///
/// This allows response processing to inspect or modify a response before
/// it is sent to the client.
pub type OnResponseHandler = Arc<
    dyn Fn(HttpResponse<BoxBody>, HttpRequest) -> HookFuture<'static, HttpResponse<BoxBody>>
        + Send
        + Sync,
>;

// -------------------- On Error --------------------

/// An asynchronous handler for errors encountered during request processing.
///
/// The handler receives the error and the request that was being processed.
/// It returns the HTTP response that should be sent to the client.
///
/// This handler can be used to centralize error responses, such as converting
/// extraction or validation errors into client-friendly responses.
///
/// The returned response is not passed through the error handler again.
pub type OnErrorHandler = Arc<dyn Fn(UnirouteError, HttpRequest) -> ErrorFuture + Send + Sync>;

/// The future returned by an error handler.
///
/// Resolves to the HTTP response that should be sent to the client.
pub type ErrorFuture = Pin<Box<dyn Future<Output = HttpResponse<BoxBody>>>>;
