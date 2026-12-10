//! Handler types used by Uniroute's request, response, and error hooks.
//!
//! Hooks provide asynchronous points in the request lifecycle where
//! applications can inspect or modify requests and responses, short-circuit
//! request processing, or customize error handling.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::error::UnirouteError;
use crate::request::HttpRequest;
use crate::types::{BoxBody, Payload};
use crate::utils::into_boxed_response;
use crate::{HttpResponse, ToResponse};

/// A boxed, pinned future returned by a response-producing hook.
///
/// The future resolves directly to a response value. The `Send` bound
/// allows it to be used by Uniroute's asynchronous request-processing
/// pipeline.
pub(crate) type HookFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// -------------------- On Request --------------------

/// The outcome of an on-request hook.
///
/// An on-request hook can either allow request processing to continue with
/// a request and payload, or stop processing early by returning a response.
pub enum OnRequest {
    /// Continue processing with the supplied request and payload.
    ///
    /// The returned request and payload are passed to the next stage of
    /// request processing.
    Request {
        /// The request to pass to the next processing stage.
        request: HttpRequest,

        /// The request body payload to pass to the next processing stage.
        payload: Payload,
    },

    /// Stop request processing and return this response.
    ///
    /// The normal request-handling pipeline is short-circuited, and this
    /// response is used as the result of the request.
    ///
    /// The response can be any type implementing [`crate::ToResponse`].
    Response(
        /// The response returned without route matching or handler execution.
        HttpResponse,
    ),
}

impl OnRequest {
    /// Creates an outcome that short-circuits request processing.
    ///
    /// The response can be any type implementing [`ToResponse`].
    pub fn response<R: ToResponse>(response: R) -> Self {
        Self::Response(into_boxed_response(response))
    }
}

/// An asynchronous handler for incoming requests.
///
/// The handler receives an [`HttpRequest`] and its [`Payload`], and returns
/// a future resolving directly to an [`OnRequest`] outcome.
///
/// It can modify the request or payload before allowing processing to
/// continue, or return a response to short-circuit normal request handling.
/// The response can be any type implementing [`crate::ToResponse`].
///
/// The handler is stored behind an [`Arc`] and must implement `Send + Sync`
/// so it can be shared safely.
pub type OnRequestHandler =
    Arc<dyn Fn(HttpRequest, Payload) -> HookFuture<'static, OnRequest> + Send + Sync>;

// -------------------- On Response --------------------

/// An asynchronous handler for outgoing responses.
///
/// The handler receives the response and the request that produced it.
/// It returns a future resolving to the response that should continue
/// through the response pipeline.
///
/// This hook can inspect or modify response metadata or its body before
/// the response is sent to the client. The returned value can be any type
/// implementing [`crate::ToResponse`].
///
/// The handler is stored behind an [`Arc`] and must implement `Send + Sync`.
pub type OnResponseHandler<R = HttpResponse<BoxBody>> =
    Arc<dyn Fn(HttpResponse<BoxBody>, HttpRequest) -> HookFuture<'static, R> + Send + Sync>;

// -------------------- On Error --------------------

/// An asynchronous handler for errors encountered during request processing.
///
/// The handler receives the [`UnirouteError`] and the [`HttpRequest`] that
/// was being processed. It returns the response that should be sent to
/// the client.
///
/// This can be used to centralize error handling, for example by converting
/// extraction or validation errors into application-specific responses.
/// The returned value can be any type implementing [`crate::ToResponse`].
///
/// The response returned by this handler is not passed through the error
/// handler again.
pub type OnErrorHandler<R = HttpResponse<BoxBody>> =
    Arc<dyn Fn(UnirouteError, HttpRequest) -> ErrorFuture<R> + Send + Sync>;

/// The future returned by an [`OnErrorHandler`].
///
/// Resolves directly to the response that should be sent to the client.
/// The response can be any type implementing [`crate::ToResponse`].
pub type ErrorFuture<R = HttpResponse<BoxBody>> = HookFuture<'static, R>;
