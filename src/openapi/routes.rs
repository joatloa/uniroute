//! The built-in routes that serve the document and the reference page.

use bytes::Bytes;
use http::{Method, header::ALLOW};

use crate::{
    HttpResponse, UnirouteError,
    openapi::{reference::reference_html, router::OpenApiState},
    types::BoxBody,
    utils::without_body,
};

// -------------------- Built-in Routes --------------------

impl OpenApiState {
    /// Answers a request for one of the built-in routes.
    ///
    /// Returns `Ok(None)` for every other path. Methods other than `GET` and
    /// `HEAD` are answered with `405 Method Not Allowed`.
    pub(crate) fn respond(
        &self,
        path: &str,
        method: &Method,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        let config = &self.config;

        // ----- Match path
        if config.disabled {
            return Ok(None);
        }

        let is_reference = config.reference_path.as_deref() == Some(path);
        let is_json = config.json_path.as_deref() == Some(path);

        if !is_reference && !is_json {
            return Ok(None);
        }

        // ----- Check method
        if method != Method::GET && method != Method::HEAD {
            let response = HttpResponse::MethodNotAllowed()
                .insert_header((ALLOW, "GET, HEAD"))
                .finish();

            return Ok(Some(response));
        }

        // ----- Generate document
        // Generated for the page too, so that an invalid document is noticed there.
        let document = self.json()?;

        // ----- Build response
        let response = match config.json_path.as_deref() {
            Some(_) if is_json => HttpResponse::Ok()
                .content_type("application/json")
                .body(document),
            Some(spec_url) => HttpResponse::Ok()
                .content_type("text/html; charset=utf-8")
                .body(reference_html(&self.script, spec_url)),
            None => HttpResponse::NotFound().finish(),
        };

        Ok(Some(if method == Method::HEAD {
            without_body(response)
        } else {
            response
        }))
    }

    /// The document served over HTTP. It is generated once.
    fn json(&self) -> Result<Bytes, UnirouteError> {
        // ----- Cached document
        if let Some(json) = self.json.get() {
            return Ok(json.clone());
        }

        // ----- Generate document
        let document = self
            .generate(&self.config.title, &self.config.document_version)
            .map_err(|error| UnirouteError::Internal(Box::new(error)))?;
        let json = serde_json::to_vec(&document)
            .map_err(|error| UnirouteError::Serialization(Box::new(error)))?;

        Ok(self.json.get_or_init(|| json.into()).clone())
    }
}
