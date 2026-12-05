use std::{collections::HashMap, future::Future, sync::Arc};

use http::{HeaderValue, Method, header::ALLOW};
use matchit::Router as PathRouter;
use serde_json::{Map, Value};
use utoipa::openapi::{Info, OpenApi, Paths};

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse,
    endpoint::OpenApiMetadata,
    error::UnirouteError,
    handler::{ErasedHandler, HandlerMatch},
    openapi::{openapi_method_name, openapi_operation},
    types::{BoxBody, OnRequest, OnRequestHandler, OnResponseHandler, Payload},
};

// -------------------- Route errors --------------------

#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    #[error("route has no HTTP methods: {0}")]
    NoMethods(String),

    #[error("duplicate registration for method {method} and path {path}")]
    DuplicateMethod { path: String, method: Method },

    #[error("route registration failed: {0}")]
    Matchit(#[from] matchit::InsertError),
}

// -------------------- Router --------------------

#[derive(Default)]
pub struct Router {
    pub(crate) routes: PathRouter<HashMap<Method, Box<dyn ErasedHandler>>>,

    // OpenAPI metadata, stored per registered path and method.
    openapi_operations: Vec<(String, Method, OpenApiMetadata)>,

    pub(crate) extensions: Arc<Extensions>,

    pub(crate) on_request: Option<OnRequestHandler>,
    pub(crate) on_response: Option<OnResponseHandler>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn handle(
        &self,
        mut request: HttpRequest,
        mut payload: Payload,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        // ----- On Request
        if let Some(on_request) = &self.on_request {
            match on_request(request, payload).await? {
                OnRequest::Request {
                    request: new_request,
                    payload: new_payload,
                } => {
                    request = new_request;
                    payload = new_payload;
                }

                OnRequest::Response(response) => {
                    return Ok(Some(response));
                }
            }
        }

        // ----- Endpoint
        let handler = match self.get_handler(&mut request) {
            HandlerMatch::Found(handler) => handler,
            HandlerMatch::NotFound => return Ok(None),
            HandlerMatch::MethodNotAllowed(methods) => {
                let allow = methods
                    .iter()
                    .map(Method::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");

                let value = HeaderValue::from_str(&allow)
                    .map_err(|err| UnirouteError::Internal(Box::new(err)))?;

                return Ok(Some(
                    HttpResponse::MethodNotAllowed()
                        .insert_header(ALLOW, value)
                        .finish(),
                ));
            }
        };

        let response = handler.call(&request, &mut payload).await?;

        // ----- On Response
        match &self.on_response {
            Some(on_response) => Ok(Some(on_response(response, request).await?)),
            None => Ok(Some(response)),
        }
    }

    fn get_handler(&self, request: &mut HttpRequest) -> HandlerMatch<'_> {
        let matched = match self.routes.at(request.path()) {
            Ok(matched) => matched,
            Err(_) => return HandlerMatch::NotFound,
        };

        let Some(handler) = matched.value.get(request.method()) else {
            let mut methods: Vec<_> = matched.value.keys().cloned().collect();
            methods.sort_unstable();

            return HandlerMatch::MethodNotAllowed(methods);
        };

        *request.match_info_mut() = matched
            .params
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();

        HandlerMatch::Found(handler.as_ref())
    }

    // ----- Hooks
    pub fn on_request<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpRequest, Payload) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<OnRequest, UnirouteError>> + 'static,
    {
        self.on_request = Some(Box::new(move |request, payload| {
            Box::pin(handler(request, payload))
        }));

        self
    }
    pub fn on_response<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(HttpResponse<BoxBody>, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse<BoxBody>, UnirouteError>> + 'static,
    {
        self.on_response = Some(Box::new(move |response, request| {
            Box::pin(handler(response, request))
        }));

        self
    }

    // ----- Endpoint registration
    pub fn endpoint(mut self, endpoint: Endpoint) -> Result<Self, RouteError> {
        self.register_endpoint(endpoint)?;
        Ok(self)
    }
    pub fn extend_endpoints(mut self, endpoints: Vec<Endpoint>) -> Result<Self, RouteError> {
        for endpoint in endpoints {
            self.register_endpoint(endpoint)?;
        }

        Ok(self)
    }
    fn register_endpoint(&mut self, endpoint: Endpoint) -> Result<(), RouteError> {
        let path = endpoint.path;
        let methods = endpoint.options.methods;
        let open_api = endpoint.open_api;

        if methods.is_empty() {
            return Err(RouteError::NoMethods(path));
        }

        let Some(handler) = endpoint.handler else {
            return Ok(());
        };

        // Check for duplicate methods before mutating the route.
        if let Ok(matched) = self.routes.at(&path) {
            for method in &methods {
                if matched.value.contains_key(method) {
                    return Err(RouteError::DuplicateMethod {
                        path,
                        method: method.clone(),
                    });
                }
            }

            // Add the new methods to the existing route.
            let matched = self.routes.at_mut(&path).expect("route was just found");

            for method in &methods {
                matched.value.insert(method.clone(), handler.clone_box());
            }
        } else {
            // Register a new route.
            let route_methods = methods
                .iter()
                .cloned()
                .map(|method| (method, handler.clone_box()))
                .collect();

            self.routes.insert(path.clone(), route_methods)?;
        }

        // Record OpenAPI metadata only after successful route registration.
        if let Some(metadata) = open_api {
            for method in methods {
                self.openapi_operations
                    .push((path.clone(), method, metadata.clone()));
            }
        }

        Ok(())
    }

    // ----- OpenAPI

    /// Generate an OpenAPI document from the registered endpoint metadata.
    ///
    /// Endpoints without `.open_api(...)` metadata are omitted.
    pub fn openapi(
        &self,
        title: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<OpenApi, serde_json::Error> {
        let mut paths = Map::<String, Value>::new();

        for (path, method, metadata) in &self.openapi_operations {
            let Some(method_name) = openapi_method_name(method) else {
                continue;
            };

            let operation = openapi_operation(metadata)?;

            let path_item = paths
                .entry(path.clone())
                .or_insert_with(|| Value::Object(Map::new()));

            if let Some(path_item) = path_item.as_object_mut() {
                path_item.insert(method_name.to_string(), operation);
            }
        }

        let paths = serde_json::from_value::<Paths>(Value::Object(paths))?;

        Ok(OpenApi::new(Info::new(title.into(), version.into()), paths))
    }

    // ----- Application Data

    /// Register application data.
    pub fn app_data<T: Send + Sync + 'static>(mut self, data: T) -> Self {
        Arc::get_mut(&mut self.extensions)
            .expect("cannot modify app data after sharing the router")
            .insert(Arc::new(data));

        self
    }

    /// Get registered application data.
    pub fn get_app_data<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.extensions.get::<Arc<T>>().map(Arc::as_ref)
    }
}
