use std::collections::HashMap;

use http::{Method, Request};
use matchit::Router as PathRouter;

use crate::Endpoint;

pub struct Router {
    endpoints: Vec<Endpoint>,
    routes: PathRouter<HashMap<Method, usize>>,

    on_request: Option<fn()>,
    on_response: Option<fn()>,
}

impl Router {
    pub fn new() -> Self {
        Self {
            endpoints: Vec::new(),
            routes: PathRouter::new(),
            on_request: None,
            on_response: None,
        }
    }

    pub fn handle<B>(&self, request: Request<B>) {
        if let Some(on_request) = self.on_request {
            on_request();
        }

        let path = request.uri().path();
        let method = request.method();
        if let Some(endpoint) = self.find_endpoint(path, method) {
            let handler = &endpoint.handler;

            handler();
        }

        if let Some(on_response) = self.on_response {
            on_response();
        }
    }

    // ----- Hooks
    pub fn on_request(mut self, callback: fn()) -> Self {
        self.on_request = Some(callback);
        self
    }
    pub fn on_response(mut self, callback: fn()) -> Self {
        self.on_response = Some(callback);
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
    pub fn find_endpoint(&self, path: &str, method: &Method) -> Option<&Endpoint> {
        let matched = self.routes.at(path).ok()?;
        let index = matched.value.get(method)?;

        self.endpoints.get(*index)
    }
}
