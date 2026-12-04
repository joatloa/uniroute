pub struct Endpoint {
    pub(crate) path: String,
    pub(crate) handler: fn(),
}

impl Endpoint {
    pub fn path(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            handler: || {},
        }
    }

    pub fn handler(mut self, handler: fn()) -> Self {
        self.handler = handler;
        self
    }
}
