use std::future::Future;
use std::{collections::HashMap, sync::Arc};

use http::Method;
use matchit::Router as PathRouter;

use crate::{
    Endpoint, Extensions, HttpRequest, HttpResponse,
    error::UnirouteError,
    types::{BoxBody, OnRequest, OnRequestHandler, OnResponseHandler, Payload},
};

pub struct Router {
    pub(crate) endpoints: Vec<Endpoint>,
    pub(crate) routes: PathRouter<HashMap<Method, usize>>,

    pub(crate) extensions: Arc<Extensions>,

    pub(crate) on_request: Option<OnRequestHandler>,
    pub(crate) on_response: Option<OnResponseHandler>,
}

impl Router {
    pub fn new() -> Self {
        Self {
            endpoints: Vec::new(),
            routes: PathRouter::new(),
            extensions: Arc::new(Extensions::new()),
            on_request: None,
            on_response: None,
        }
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

        // Find Endpoint
        let Some((endpoint, params)) = self.find_endpoint(request.path(), request.method()) else {
            return Ok(None);
        };

        // Set Route Parameters
        *request.match_info_mut() = params;

        // Execute Handler
        let response = if let Some(handler) = &endpoint.handler {
            Some(handler.call(&request, &mut payload).await?)
        } else {
            None
        };

        // ----- On Response
        let res = match (self.on_response.as_ref(), response) {
            (Some(on_response), Some(response)) => Ok(Some(on_response(response, request).await?)),
            (_, response) => Ok(response),
        };

        res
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

    // ----- Endpoints
    pub fn endpoint(mut self, endpoint: Endpoint) -> Result<Self, matchit::InsertError> {
        let path = endpoint.path.clone();
        let method = endpoint.options.method.clone();
        let index = self.endpoints.len();

        if let Ok(matched) = self.routes.at_mut(&path) {
            matched.value.insert(method, index);
        } else {
            self.routes
                .insert(&path, HashMap::from([(method, index)]))?;
        }

        self.endpoints.push(endpoint);

        Ok(self)
    }
    pub fn extend_endpoints(
        mut self,
        endpoints: Vec<Endpoint>,
    ) -> Result<Self, matchit::InsertError> {
        for endpoint in endpoints {
            let path = endpoint.path.clone();
            let method = endpoint.options.method.clone();
            let index = self.endpoints.len();

            if let Ok(matched) = self.routes.at_mut(&path) {
                matched.value.insert(method, index);
            } else {
                self.routes
                    .insert(&path, HashMap::from([(method, index)]))?;
            }

            self.endpoints.push(endpoint);
        }

        Ok(self)
    }
    fn find_endpoint(
        &self,
        path: &str,
        method: &Method,
    ) -> Option<(&Endpoint, HashMap<String, String>)> {
        let matched = self.routes.at(path).ok()?;

        let index = matched.value.get(method)?;

        let endpoint = self.endpoints.get(*index)?;

        let params = matched
            .params
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();

        Some((endpoint, params))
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
