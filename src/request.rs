use std::{collections::HashMap, sync::Arc};

use http::{Method, Uri, Version, header::HeaderMap, request::Parts};

use crate::Extensions;

pub struct HttpRequest {
    parts: Parts,
    extensions: Extensions,
    app_data: Arc<Extensions>,
    match_info: HashMap<String, String>,
}

impl HttpRequest {
    pub(crate) fn new(
        parts: Parts,
        app_data: Arc<Extensions>,
        match_info: HashMap<String, String>,
    ) -> Self {
        Self {
            parts,
            extensions: Extensions::default(),
            app_data,
            match_info,
        }
    }

    // ----- Request metadata -----
    pub fn method(&self) -> &Method {
        &self.parts.method
    }
    pub fn uri(&self) -> &Uri {
        &self.parts.uri
    }
    pub fn version(&self) -> Version {
        self.parts.version
    }
    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }
    pub fn path(&self) -> &str {
        self.uri().path()
    }
    pub fn query_string(&self) -> &str {
        self.uri().query().unwrap_or_default()
    }

    // ----- Route parameters -----
    pub fn match_info(&self) -> &HashMap<String, String> {
        &self.match_info
    }
    pub fn match_info_mut(&mut self) -> &mut HashMap<String, String> {
        &mut self.match_info
    }

    // ----- Request extensions -----
    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }
    pub fn extensions_mut(&mut self) -> &mut Extensions {
        &mut self.extensions
    }

    // ----- Application data -----
    pub fn app_data<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.app_data.get::<Arc<T>>().cloned()
    }
}
