use std::{collections::HashMap, sync::Arc};

use http::{HeaderValue, Method, header::ALLOW};
use matchit::Router as PathRouter;
use utoipa::openapi::OpenApi;

use crate::{
    HttpRequest, HttpResponse, OnRequest, OpenApiConfig, OpenApiMetadata, Payload, UnirouteError,
    endpoint::UtoipaPathMetadata,
    middleware::{MiddlewareFunction, compose},
    openapi::generate_openapi,
    router::{RegisteredRoute, RouterInner},
    types::{BoxBody, OnRequestHandler, OnResponseHandler},
};

/// Processes an incoming request using the router's registered configuration.
///
/// Router-level middleware wraps the request-dispatch pipeline. If dispatch
/// or middleware execution returns an error, the configured error handler is
/// invoked when one is registered.
///
/// Returns `Ok(Some(response))` when request processing produces a response.
/// If no error handler is configured, an error from the processing pipeline
/// is returned as `Err`.
pub(crate) async fn handle_request(
    inner: &RouterInner,
    request: HttpRequest,
    payload: Payload,
) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
    let error_request = request.clone();
    let on_error = inner.on_error.clone();

    // ----- Dispatch
    let routes = Arc::clone(&inner.routes);
    let on_request = inner.on_request.clone();
    let on_response = inner.on_response.clone();
    let openapi_operations = inner.openapi_operations.clone();
    let openapi_config = inner.openapi_config.clone();
    let utoipa_paths = inner.utoipa_paths.clone();
    let imported_document = inner.openapi_document.clone();

    let terminal: MiddlewareFunction = Box::new(move |request, payload| {
        Box::pin(dispatch(
            Arc::clone(&routes),
            on_request.clone(),
            on_response.clone(),
            openapi_operations.clone(),
            utoipa_paths.clone(),
            imported_document.clone(),
            openapi_config.clone(),
            request,
            payload,
        ))
    });

    // ----- Router middleware
    let middlewares = inner
        .middlewares
        .iter()
        .map(|middleware| middleware.clone_box())
        .collect();

    let next = compose(middlewares, terminal);

    // ----- Error handling
    match next(request, payload).await {
        Ok(response) => Ok(Some(response)),

        Err(error) => match on_error {
            Some(handler) => {
                let response = handler(error, error_request).await;
                Ok(Some(response))
            }
            None => Err(error),
        },
    }
}

// -------------------- Request dispatch --------------------

/// Dispatches a request after router-level middleware has completed.
///
/// This function owns the route table and hooks required to process the
/// request, allowing it to be used as the terminal continuation of the router
/// middleware pipeline.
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
    routes: Arc<PathRouter<HashMap<Method, RegisteredRoute>>>,
    on_request: Option<OnRequestHandler>,
    on_response: Option<OnResponseHandler>,
    openapi_operations: Vec<(String, Method, OpenApiMetadata)>,
    utoipa_paths: Vec<UtoipaPathMetadata>,
    imported_document: Option<Arc<OpenApi>>,
    openapi_config: Option<OpenApiConfig>,
    mut request: HttpRequest,
    mut payload: Payload,
) -> Result<HttpResponse<BoxBody>, UnirouteError> {
    // ----- On request
    if let Some(on_request) = on_request {
        match on_request(request, payload).await? {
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
    if let Some(config) = openapi_config.as_ref().filter(|config| !config.disabled) {
        if let Some(response) = openapi_response(
            config,
            &openapi_operations,
            &utoipa_paths,
            imported_document.as_deref(),
            request.path(),
            request.method(),
        )? {
            return Ok(response);
        }
    }

    // ----- Route matching
    let matched = match routes.at(&*request.path()) {
        Ok(matched) => matched,
        Err(_) => {
            return Ok(HttpResponse::NotFound().finish());
        }
    };

    let Some(route) = matched.value.get(&*request.method()) else {
        let mut methods: Vec<_> = matched.value.keys().cloned().collect();
        methods.sort_unstable();

        let allow = methods
            .iter()
            .map(Method::as_str)
            .collect::<Vec<_>>()
            .join(", ");

        let value =
            HeaderValue::from_str(&allow).map_err(|err| UnirouteError::Internal(Box::new(err)))?;

        return Ok(HttpResponse::MethodNotAllowed()
            .insert_header(ALLOW, value)
            .finish());
    };

    // Populate route parameters before endpoint middleware executes.
    *request.match_info_mut() = matched
        .params
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    // Clone the route components so the endpoint pipeline owns them.
    let (handler, middlewares) = route.clone_parts();

    // ----- Handler
    let terminal: MiddlewareFunction = Box::new(move |request, mut payload| {
        Box::pin(async move {
            let response = handler.call(&request, &mut payload).await?;

            // The on-response hook runs only after a successful handler response.
            match on_response {
                Some(on_response) => on_response(response, request).await,
                None => Ok(response),
            }
        })
    });

    // The first registered endpoint middleware executes first.
    let next = compose(middlewares, terminal);

    next(request, payload).await
}

/// Resolves a request targeting one of the configured built-in OpenAPI endpoints.
///
/// Returns `Ok(None)` when the request path does not match either configured
/// OpenAPI path. Returns a response for matching paths, including a
/// `405 Method Not Allowed` response when the request method is not `GET`.
///
/// The JSON endpoint returns the generated OpenAPI document. The reference
/// endpoint returns an HTML page that loads Scalar and displays the document.
fn openapi_response(
    config: &OpenApiConfig,
    operations: &[(String, Method, OpenApiMetadata)],
    utoipa_paths: &[UtoipaPathMetadata],
    imported_document: Option<&OpenApi>,
    path: &str,
    method: &Method,
) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
    let is_reference = config.reference_path.as_deref() == Some(path);
    let is_json = config.json_path.as_deref() == Some(path);

    if config.disabled || (!is_reference && !is_json) {
        return Ok(None);
    }

    if method != &Method::GET {
        let response = HttpResponse::MethodNotAllowed()
            .insert_header(ALLOW, HeaderValue::from_static("GET"))
            .finish();

        return Ok(Some(response));
    }

    let document = generate_openapi(
        operations,
        utoipa_paths,
        imported_document,
        Some(config),
        config.title.clone(),
        config.document_version.clone(),
    )
    .map_err(|error| UnirouteError::Internal(Box::new(error)))?;

    if is_json {
        let response = HttpResponse::Ok()
            .json(&document)
            .map_err(|error| UnirouteError::Serialization(Box::new(error)))?;

        return Ok(Some(response));
    }

    let Some(spec_url) = config.json_path.as_deref() else {
        return Ok(Some(HttpResponse::NotFound().finish()));
    };

    let html = scalar_reference_html(spec_url);

    Ok(Some(
        HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(html),
    ))
}

/// Builds the HTML document hosting Scalar's API reference component.
///
/// The generated page loads Scalar from its CDN and configures it to fetch
/// the OpenAPI document from `spec_url`.
fn scalar_reference_html(spec_url: &str) -> String {
    let spec_url =
        serde_json::to_string(spec_url).expect("Failed to serialize OpenAPI specification URL");

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>API Reference</title>
  <style>
    html, body {{
      margin: 0;
      min-height: 100%;
    }}
  </style>
</head>
<body>
  <div id="app"></div>

  <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
  <script>
    Scalar.createApiReference('#app', {{
      url: {spec_url}
    }});
  </script>
</body>
</html>"#
    )
}
