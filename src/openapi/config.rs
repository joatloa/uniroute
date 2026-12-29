//! Document-level configuration.

use utoipa::openapi::{
    Components, ExternalDocs, OpenApiVersion, Server, Tag, security::SecurityRequirement,
};

// -------------------- Configuration --------------------

/// Document-level configuration for generated OpenAPI documents.
///
/// `OpenApiConfig` controls document-level OpenAPI settings and the optional
/// built-in documentation endpoints.
///
/// Its `title` and `document_version` are used when the built-in JSON and
/// Scalar routes generate a document. When calling
/// [`Router::openapi`](crate::Router::openapi) directly, the method's
/// `title` and `version` arguments initialize a new document instead; an
/// imported document retains its own `info` section.
/// The remaining settings configure API servers, reusable components,
/// global security requirements, tags, external documentation, and the
/// paths used by the built-in endpoints.
///
/// By default, Uniroute generates an OpenAPI document with the title
/// `"Uniroute API"` and version `"0.1.0"`. The Scalar reference page and
/// OpenAPI JSON endpoint are enabled at `/api/reference` and
/// `/api/openapi.json`, respectively.
///
/// # Example
///
/// ```
/// use uniroute::OpenApiConfig;
///
/// let config = OpenApiConfig::new("My API", "1.0.0")
///     .reference_path("/docs")
///     .json_path("/docs/openapi.json");
/// ```
///
/// To disable the built-in documentation routes entirely, use
/// [`disabled`](Self::disabled). Individual routes can also be disabled
/// with [`without_reference`](Self::without_reference) and
/// [`without_json`](Self::without_json).
#[derive(Clone)]
pub struct OpenApiConfig {
    /// API title used by the built-in OpenAPI routes when generating a document.
    ///
    /// Direct calls to [`Router::openapi`](crate::Router::openapi) use the
    /// title passed to that method when initializing a new document.
    pub title: String,

    /// API version used by the built-in OpenAPI routes when generating a document.
    ///
    /// This is distinct from the OpenAPI specification version configured
    /// through the `version` field. Direct calls to
    /// [`Router::openapi`](crate::Router::openapi) use the method's `version`
    /// argument when initializing a new document.
    pub document_version: String,

    /// Path serving the Scalar API reference page.
    ///
    /// Set to `None` to disable the reference page.
    pub reference_path: Option<String>,

    /// Path serving the generated OpenAPI JSON document.
    ///
    /// Set to `None` to disable the JSON endpoint.
    pub json_path: Option<String>,

    /// Whether both built-in OpenAPI routes are disabled.
    ///
    /// When `true`, neither the Scalar reference page nor the OpenAPI
    /// JSON endpoint is registered.
    pub disabled: bool,

    /// The OpenAPI specification version to generate.
    ///
    /// This controls the `openapi` field in the generated document.
    /// When `None`, the version provided by the initialized or imported
    /// document is retained.
    pub version: Option<OpenApiVersion>,

    /// Servers that expose this API.
    ///
    /// When provided, these replace the document-level server definitions.
    pub servers: Option<Vec<Server>>,

    /// Reusable schemas, parameters, responses, and security schemes.
    ///
    /// Entries are merged into the document's components. Existing
    /// entries with identical definitions are accepted; conflicting
    /// definitions produce an [`OpenApiError::DuplicateComponent`](crate::OpenApiError::DuplicateComponent).
    pub components: Option<Components>,

    /// Security requirements applied to all operations unless overridden.
    ///
    /// These requirements are written to the document-level `security`
    /// field.
    pub security: Option<Vec<SecurityRequirement>>,

    /// Global tags available to operations.
    pub tags: Option<Vec<Tag>>,

    /// Additional documentation for the API.
    ///
    /// This is written to the document-level `externalDocs` field.
    pub external_docs: Option<ExternalDocs>,

    /// The default JSON Schema dialect used by schemas in this document.
    ///
    /// This is written to the `jsonSchemaDialect` field.
    pub json_schema_dialect: Option<String>,

    /// URI identifying this OpenAPI document.
    ///
    /// This is written to the `$self` field.
    pub self_uri: Option<String>,
}

impl Default for OpenApiConfig {
    /// Creates the default OpenAPI configuration.
    ///
    /// The default configuration enables both built-in documentation
    /// routes and uses the title `"Uniroute API"` and document version
    /// `"0.1.0"`.
    fn default() -> Self {
        Self {
            title: "Uniroute API".into(),
            document_version: "0.1.0".into(),
            reference_path: Some("/api/reference".into()),
            json_path: Some("/api/openapi.json".into()),
            disabled: false,
            version: None,
            servers: None,
            components: None,
            security: None,
            tags: None,
            external_docs: None,
            json_schema_dialect: None,
            self_uri: None,
        }
    }
}

impl OpenApiConfig {
    /// Creates an OpenAPI configuration with the supplied document title
    /// and API version.
    ///
    /// All other settings retain their default values.
    ///
    /// # Arguments
    ///
    /// * `title` - The title of the API described by the document.
    /// * `version` - The API version displayed in the document's `info` section.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::OpenApiConfig;
    ///
    /// let config = OpenApiConfig::new("Example API", "2.0.0");
    /// assert_eq!(config.title, "Example API");
    /// assert_eq!(config.document_version, "2.0.0");
    /// ```
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            document_version: version.into(),
            ..Self::default()
        }
    }

    /// Changes the path used by the Scalar API reference page.
    ///
    /// A leading slash is added automatically when the supplied path
    /// does not already start with one.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::OpenApiConfig;
    ///
    /// let config = OpenApiConfig::default().reference_path("docs");
    /// assert_eq!(config.reference_path.as_deref(), Some("/docs"));
    /// ```
    pub fn reference_path(mut self, path: impl Into<String>) -> Self {
        self.reference_path = Some(normalize_openapi_path(path.into()));
        self
    }

    /// Changes the path used by the OpenAPI JSON endpoint.
    ///
    /// A leading slash is added automatically when the supplied path
    /// does not already start with one.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::OpenApiConfig;
    ///
    /// let config = OpenApiConfig::default().json_path("openapi.json");
    /// assert_eq!(config.json_path.as_deref(), Some("/openapi.json"));
    /// ```
    pub fn json_path(mut self, path: impl Into<String>) -> Self {
        self.json_path = Some(normalize_openapi_path(path.into()));
        self
    }

    /// Disables both built-in OpenAPI routes.
    ///
    /// This sets [`disabled`](Self::disabled) to `true`. The configured
    /// paths are retained, but the routes are disabled.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::OpenApiConfig;
    ///
    /// let config = OpenApiConfig::default().disabled();
    /// assert!(config.disabled);
    /// ```
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    /// Disables only the Scalar API reference page.
    ///
    /// The OpenAPI JSON endpoint remains enabled if it has not otherwise
    /// been disabled.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::OpenApiConfig;
    ///
    /// let config = OpenApiConfig::default().without_reference();
    /// assert!(config.reference_path.is_none());
    /// assert!(config.json_path.is_some());
    /// ```
    pub fn without_reference(mut self) -> Self {
        self.reference_path = None;
        self
    }

    /// Disables the OpenAPI JSON endpoint and the Scalar reference page.
    ///
    /// The Scalar page depends on the JSON document, so disabling the
    /// JSON endpoint also disables the reference page.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::OpenApiConfig;
    ///
    /// let config = OpenApiConfig::default().without_json();
    /// assert!(config.json_path.is_none());
    /// assert!(config.reference_path.is_none());
    /// ```
    pub fn without_json(mut self) -> Self {
        self.json_path = None;
        self.reference_path = None;
        self
    }
}

// -------------------- Paths --------------------

/// Ensures that an OpenAPI route path starts with `/`.
///
/// Paths that already have a leading slash are returned unchanged.
fn normalize_openapi_path(path: String) -> String {
    if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    }
}
