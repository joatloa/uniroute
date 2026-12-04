use std::collections::HashMap;

use bytes::Bytes;
use http::{Method, Request, Response};
use http_body::Body;
use http_body_util::BodyExt;
use matchit::Router as PathRouter;

use crate::{
    BoxBody, BoxError, Endpoint, Extensions, Payload,
    hooks::{OnRequest, OnRequestHandler, OnResponseHandler, RequestInfo},
};

pub struct Router {
    endpoints: Vec<Endpoint>,
    routes: PathRouter<HashMap<Method, usize>>,

    extensions: Extensions,

    on_request: Option<OnRequestHandler>,
    on_response: Option<OnResponseHandler>,
}

impl Router {
    pub fn new() -> Self {
        Self {
            endpoints: Vec::new(),
            routes: PathRouter::new(),
            extensions: Extensions::new(),
            on_request: None,
            on_response: None,
        }
    }

    pub async fn handle<B>(
        &self,
        request: Request<B>,
    ) -> Result<Option<Response<BoxBody>>, BoxError>
    where
        B: Body<Data = Bytes> + 'static,
        B::Error: Into<BoxError>,
    {
        // ----- Convert Request Body
        let (parts, body) = request.into_parts();

        let payload: Payload = Box::pin(body.map_err(Into::into));

        let request = Request::from_parts(parts, payload);

        // ----- On Request
        let request = if let Some(on_request) = &self.on_request {
            match on_request(request).await? {
                OnRequest::Request(request) => request,
                OnRequest::Response(response) => return Ok(Some(response)),
            }
        } else {
            request
        };

        // ----- Preserve Request Information
        let request_info = RequestInfo {
            method: request.method().clone(),
            uri: request.uri().clone(),
            version: request.version(),
            headers: request.headers().clone(),
        };

        // ----- Find Endpoint
        let Some((endpoint, params)) = self.find_endpoint(request.uri().path(), request.method())
        else {
            return Ok(None);
        };

        // ----- Extract Request Parts
        let (parts, payload) = request.into_parts();

        // ----- Route Extensions
        let mut route_extensions = Extensions::new();
        route_extensions.insert(params);

        // ----- Execute Handler
        let response = if let Some(handler) = &endpoint.handler {
            Some(
                handler
                    .call(parts, payload, &route_extensions, &self.extensions)
                    .await?,
            )
        } else {
            None
        };

        // ----- On Response
        let response = match (self.on_response.as_ref(), response) {
            (Some(on_response), Some(response)) => Some(on_response(response, request_info).await?),
            (_, response) => response,
        };

        Ok(response)
    }

    // ----- Hooks
    pub fn on_request<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Request<Payload>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<OnRequest, BoxError>> + 'static,
    {
        self.on_request = Some(Box::new(move |request| Box::pin(handler(request))));

        self
    }
    pub fn on_response<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Response<BoxBody>, RequestInfo) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Response<BoxBody>, BoxError>> + 'static,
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
}
