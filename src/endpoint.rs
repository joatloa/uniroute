use http::Method;

// ----- Options

#[derive(Clone)]
pub struct EndpointOptions {
    pub method: Method,
}

impl Default for EndpointOptions {
    fn default() -> Self {
        Self {
            method: Method::GET,
        }
    }
}

// ----- Endpoint

pub struct Endpoint {
    pub(crate) path: String,
    pub(crate) handler: fn(),
    pub(crate) options: EndpointOptions,
}

impl Endpoint {
    pub fn path(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            handler: || {},
            options: EndpointOptions::default(),
        }
    }

    pub fn handler(mut self, handler: fn()) -> Self {
        self.handler = handler;
        self
    }

    // ---- Options

    pub fn method(mut self, method: Method) -> Self {
        self.options.method = method;
        self
    }
}
