use http::Request;
use matchit::Router as PathRouter;

use crate::Endpoint;

pub struct Router {
    endpoints: Vec<Endpoint>,
    routes: PathRouter<usize>,
}

impl Router {
    pub fn new() -> Self {
        Self {
            endpoints: Vec::new(),
            routes: PathRouter::new(),
        }
    }

    pub fn handle<B>(&self, request: Request<B>) {
        let path = request.uri().path();

        if let Some(endpoint) = self.find_path(path) {
            let handler = endpoint.handler;
            handler();
        }
    }

    pub fn find_path(&self, path: &str) -> Option<&Endpoint> {
        let matched = self.routes.at(path).ok()?;

        self.endpoints.get(*matched.value)
    }

    // ----- Endpoints

    pub fn endpoint(mut self, endpoint: Endpoint) -> Result<Self, matchit::InsertError> {
        let index = self.endpoints.len();

        self.routes.insert(&endpoint.path, index)?;
        self.endpoints.push(endpoint);

        Ok(self)
    }

    pub fn extend_endpoints(
        mut self,
        endpoints: Vec<Endpoint>,
    ) -> Result<Self, matchit::InsertError> {
        for endpoint in endpoints {
            let index = self.endpoints.len();

            self.routes.insert(&endpoint.path, index)?;
            self.endpoints.push(endpoint);
        }

        Ok(self)
    }
}
