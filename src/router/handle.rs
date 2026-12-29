use std::sync::Arc;

use bytes::Bytes;
use http::{Method, StatusCode, header::ALLOW, header::CONTENT_LENGTH};

use crate::{
    HttpRequest, HttpResponse, OnRequest, Payload, PayloadTooLarge, UnirouteError,
    body_limit::{BodyLimit, DEFAULT_BODY_LIMIT},
    middleware::{Next, Terminal},
    openapi::generate_openapi,
    router::{RouterInner, reference::reference_html, table::MethodRoutes},
    types::BoxBody,
    utils::empty_body,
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
    if let Some(response) = openapi_response(&inner, request.path(), request.method())? {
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
        .map(|(key, value)| (key.to_string(), value.to_string()))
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

/// The value of the `Allow` header.
fn allowed_methods(routes: &MethodRoutes) -> String {
    let mut methods: Vec<_> = routes.keys().map(Method::as_str).collect();
    if routes.contains_key(&Method::GET) && !routes.contains_key(&Method::HEAD) {
        methods.push("HEAD");
    }
    methods.sort_unstable();

    methods.join(", ")
}

/// Drops the body, but keeps its length in the headers if it is known.
fn without_body(response: HttpResponse<BoxBody>) -> HttpResponse<BoxBody> {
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

// -------------------- Built-in routes --------------------

/// Resolves a request targeting one of the configured built-in OpenAPI endpoints.
///
/// Returns `Ok(None)` when the request path does not match either configured
/// OpenAPI path. Returns a response for matching paths, including a
/// `405 Method Not Allowed` response when the request method is neither `GET`
/// nor `HEAD`.
///
/// The JSON endpoint returns the generated OpenAPI document. The reference
/// endpoint returns an HTML page that loads Scalar and displays the document.
fn openapi_response(
    inner: &RouterInner,
    path: &str,
    method: &Method,
) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
    let Some(config) = inner
        .openapi_config
        .as_ref()
        .filter(|config| !config.disabled)
    else {
        return Ok(None);
    };
    let is_reference = config.reference_path.as_deref() == Some(path);
    let is_json = config.json_path.as_deref() == Some(path);

    if !is_reference && !is_json {
        return Ok(None);
    }

    if method != Method::GET && method != Method::HEAD {
        let response = HttpResponse::MethodNotAllowed()
            .insert_header((ALLOW, "GET, HEAD"))
            .finish();

        return Ok(Some(response));
    }

    // Generated for the page too, so that an invalid document is noticed there.
    let document = openapi_json(inner)?;

    let response = match config.json_path.as_deref() {
        Some(_) if is_json => HttpResponse::Ok()
            .content_type("application/json")
            .body(document),
        Some(spec_url) => HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(reference_html(&inner.reference_script, spec_url)),
        None => HttpResponse::NotFound().finish(),
    };

    Ok(Some(if method == Method::HEAD {
        without_body(response)
    } else {
        response
    }))
}

/// The document served over HTTP. It is generated once.
fn openapi_json(inner: &RouterInner) -> Result<Bytes, UnirouteError> {
    if let Some(json) = inner.openapi_json.get() {
        return Ok(json.clone());
    }

    let config = inner.openapi_config.clone().unwrap_or_default();
    let document = generate_openapi(
        &inner.openapi_operations,
        &inner.utoipa_paths,
        inner.openapi_document.as_deref(),
        Some(&config),
        config.title.clone(),
        config.document_version.clone(),
    )
    .map_err(|error| UnirouteError::Internal(Box::new(error)))?;
    let json = serde_json::to_vec(&document)
        .map_err(|error| UnirouteError::Serialization(Box::new(error)))?;

    Ok(inner.openapi_json.get_or_init(|| json.into()).clone())
}
