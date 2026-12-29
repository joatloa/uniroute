//! Internal request dispatch and middleware-pipeline execution.

use std::sync::Arc;

use http::{Method, StatusCode, header::ALLOW};
use percent_encoding::percent_decode_str;

use crate::{
    HttpRequest, HttpResponse, OnRequest, Payload, PayloadTooLarge, UnirouteError,
    body_limit::{BodyLimit, DEFAULT_BODY_LIMIT},
    middleware::{Next, Terminal},
    router::{RouterInner, table::MethodRoutes},
    types::BoxBody,
    utils::without_body,
};

/// Processes an incoming request using the router's registered configuration.
///
/// Router-level middleware wraps the request-dispatch pipeline. If dispatch
/// or middleware execution returns an error, the configured error handler is
/// invoked when one is registered.
///
/// Returns `Ok(Some(response))` when request processing produces a response.
/// If no error handler is configured, an error from the processing pipeline
/// is returned as `Err`, except for [`PayloadTooLarge`].
pub(crate) async fn handle_request(
    inner: &Arc<RouterInner>,
    request: HttpRequest,
    payload: Payload,
) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
    if let Some(pattern) = inner.routes.pattern(request.path()) {
        request.set_route_pattern(Arc::clone(pattern));
    }

    let error_request = request.clone();

    let limit = BodyLimit::new(inner.body_limit.unwrap_or(DEFAULT_BODY_LIMIT));
    let payload = limit.apply(payload, request.content_length());

    let terminal: Terminal = {
        let inner = Arc::clone(inner);
        Box::new(move |request, payload| Box::pin(dispatch(inner, limit, request, payload)))
    };
    let next = Next::new(Arc::clone(&inner.middlewares), terminal);

    match (next.call(request, payload).await, &inner.on_error) {
        (Ok(response), _) => Ok(Some(response)),
        (Err(error), Some(handler)) => Ok(Some(handler(error, error_request).await)),
        (Err(error), None) if error.downcast_ref::<PayloadTooLarge>().is_some() => Ok(Some(
            HttpResponse::build(StatusCode::PAYLOAD_TOO_LARGE).finish(),
        )),
        (Err(error), None) => Err(error),
    }
}

// -------------------- Request dispatch --------------------

/// Dispatches a request after router-level middleware has completed.
///
/// This is the terminal continuation of the router middleware pipeline.
///
/// Request processing follows these steps:
///
/// 1. Runs the optional on-request hook.
/// 2. Returns immediately if the hook produces a response.
/// 3. Resolves a matching built-in OpenAPI endpoint, if enabled.
/// 4. Matches the request path against the registered routes.
/// 5. Returns a `404 Not Found` response if no path matches.
/// 6. Returns a `405 Method Not Allowed` response, including the `Allow`
///    header, if the path matches but the HTTP method is not registered.
/// 7. Populates the request's route parameters.
/// 8. Composes and executes the endpoint middleware chain.
/// 9. Invokes the route handler and, after a successful handler response,
///    runs the optional on-response hook.
///
/// Endpoint middleware executes in registration order. The on-response hook
/// runs immediately after the handler succeeds, before the response travels
/// back through endpoint middleware.
///
/// The resulting response is subsequently passed back through router-level
/// middleware.
async fn dispatch(
    inner: Arc<RouterInner>,
    limit: BodyLimit,
    mut request: HttpRequest,
    mut payload: Payload,
) -> Result<HttpResponse<BoxBody>, UnirouteError> {
    // ----- On request
    if let Some(on_request) = &inner.on_request {
        match on_request(request, payload).await {
            OnRequest::Request {
                request: new_request,
                payload: new_payload,
            } => {
                request = new_request;
                payload = new_payload;
            }

            OnRequest::Response(response) => {
                return Ok(response);
            }
        }
    }

    // ----- Built-in OpenAPI routes
    if let Some(response) = inner.openapi.respond(request.path(), request.method())? {
        return Ok(response);
    }

    // ----- Route matching
    let Some((routes, params)) = inner.routes.find(request.path()) else {
        return Ok(HttpResponse::NotFound().finish());
    };

    // `HEAD` is answered like `GET`, without the body.
    let exact = routes.get(request.method());
    let is_implicit_head = exact.is_none() && request.method() == Method::HEAD;
    let route = match exact {
        None if is_implicit_head => routes.get(&Method::GET),
        route => route,
    };
    let Some(route) = route else {
        return Ok(HttpResponse::MethodNotAllowed()
            .insert_header((ALLOW, allowed_methods(routes)))
            .finish());
    };

    request.set_match_pattern(Arc::clone(&route.path));
    if let Some(bytes) = route.body_limit {
        limit.set(bytes);
    }

    // Populate route parameters before endpoint middleware executes.
    *request.match_info_mut() = params
        .iter()
        .map(|(key, value)| (key.to_owned(), decode_parameter(value)))
        .collect();

    // ----- Handler
    let terminal: Terminal = {
        let inner = Arc::clone(&inner);
        let handler = Arc::clone(&route.handler);
        Box::new(move |request, mut payload| {
            Box::pin(async move {
                let response = handler.call(&request, &mut payload).await?;

                // The on-response hook runs only after a successful handler response.
                Ok(match &inner.on_response {
                    Some(on_response) => on_response(response, request).await,
                    None => response,
                })
            })
        })
    };
    let response = Next::new(Arc::clone(&route.middlewares), terminal)
        .call(request, payload)
        .await?;

    Ok(if is_implicit_head {
        without_body(response)
    } else {
        response
    })
}

/// Decodes a captured path segment, or keeps it as it is if the result is not
/// valid UTF-8.
fn decode_parameter(value: &str) -> String {
    percent_decode_str(value)
        .decode_utf8()
        .map_or_else(|_| value.to_owned(), |decoded| decoded.into_owned())
}

/// The value of the `Allow` header.
fn allowed_methods(routes: &MethodRoutes) -> String {
    let mut methods: Vec<_> = routes.keys().map(Method::as_str).collect();
    if routes.contains_key(&Method::GET) && !routes.contains_key(&Method::HEAD) {
        methods.push("HEAD");
    }
    methods.sort_unstable();

    methods.join(", ")
}
