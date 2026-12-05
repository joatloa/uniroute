use std::collections::HashSet;

use serde_json::{Map, Value, json};
use thiserror::Error;
use utoipa::openapi::{
    Components, ExternalDocs, OpenApiVersion, Server, Tag, path::ParameterIn,
    security::SecurityRequirement,
};

use crate::endpoint::{Content, OpenApiMetadata, Response};

// -------------------- Configuration --------------------

/// Document-level configuration for generated OpenAPI documents.
///
/// Operation-specific metadata belongs in [`OpenApiMetadata`]. This
/// configuration describes the document as a whole.
///
/// The default configuration enables two built-in routes:
/// `/api/reference` for Scalar and `/api/openapi.json` for the generated
/// OpenAPI document. Both routes can be customized or disabled.
#[derive(Clone)]
pub struct OpenApiConfig {
    /// Title used in the generated OpenAPI document.
    pub title: String,

    /// Version used in the generated OpenAPI document.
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
    pub disabled: bool,

    /// The OpenAPI specification version to generate.
    pub version: Option<OpenApiVersion>,

    /// Servers that expose this API.
    pub servers: Option<Vec<Server>>,

    /// Reusable schemas, parameters, responses, and security schemes.
    pub components: Option<Components>,

    /// Security requirements applied to all operations unless overridden.
    pub security: Option<Vec<SecurityRequirement>>,

    /// Global tags available to operations.
    pub tags: Option<Vec<Tag>>,

    /// Additional documentation for the API.
    pub external_docs: Option<ExternalDocs>,

    /// The default JSON Schema dialect used by schemas in this document.
    pub json_schema_dialect: Option<String>,

    /// URI identifying this OpenAPI document.
    pub self_uri: Option<String>,
}

impl Default for OpenApiConfig {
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
    /// Creates an OpenAPI configuration with the supplied document title and version.
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            document_version: version.into(),
            ..Self::default()
        }
    }

    /// Changes the path used by the Scalar API reference page.
    pub fn reference_path(mut self, path: impl Into<String>) -> Self {
        self.reference_path = Some(normalize_openapi_path(path.into()));
        self
    }

    /// Changes the path used by the OpenAPI JSON endpoint.
    pub fn json_path(mut self, path: impl Into<String>) -> Self {
        self.json_path = Some(normalize_openapi_path(path.into()));
        self
    }

    /// Disables both built-in OpenAPI routes.
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    /// Disables only the Scalar API reference page.
    pub fn without_reference(mut self) -> Self {
        self.reference_path = None;
        self
    }

    /// Disables the OpenAPI JSON endpoint and the Scalar page that depends on it.
    pub fn without_json(mut self) -> Self {
        self.json_path = None;
        self.reference_path = None;
        self
    }
}

fn normalize_openapi_path(path: String) -> String {
    if path.starts_with('/') { path } else { format!("/{path}") }
}

// -------------------- Errors --------------------

/// An error encountered while generating an OpenAPI document.
#[derive(Debug, Error)]
pub enum OpenApiError {
    /// An OpenAPI metadata value could not be serialized.
    #[error("failed to serialize OpenAPI metadata: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Two operations use the same operation ID.
    #[error("duplicate OpenAPI operation ID `{0}`")]
    DuplicateOperationId(String),

    /// An operation declares the same parameter more than once.
    #[error("duplicate parameter `{name}` in `{location}` for path `{path}`")]
    DuplicateParameter {
        /// The route path containing the duplicate parameter.
        path: String,

        /// The parameter name.
        name: String,

        /// The parameter location.
        location: String,
    },

    /// A path template parameter has no corresponding OpenAPI parameter.
    #[error("path parameter `{parameter}` in `{path}` is not documented")]
    MissingPathParameter {
        /// The route path containing the undocumented parameter.
        path: String,

        /// The missing parameter name.
        parameter: String,
    },

    /// An operation documents the same response status more than once.
    #[error("duplicate response status `{status}` for path `{path}`")]
    DuplicateResponseStatus {
        /// The route path containing the duplicate response.
        path: String,

        /// The duplicated HTTP status code.
        status: u16,
    },
}

// -------------------- HTTP Methods --------------------

/// Converts a supported HTTP method into its lowercase OpenAPI operation key.
///
/// OpenAPI uses lowercase method names as keys under a path item, such as
/// `get`, `post`, or `delete`.
///
/// Returns `None` for methods that are not supported as OpenAPI operations.
pub(crate) fn openapi_method_name(method: &http::Method) -> Option<&'static str> {
    match method.as_str() {
        "GET" => Some("get"),
        "POST" => Some("post"),
        "PUT" => Some("put"),
        "DELETE" => Some("delete"),
        "OPTIONS" => Some("options"),
        "HEAD" => Some("head"),
        "PATCH" => Some("patch"),
        "TRACE" => Some("trace"),
        _ => None,
    }
}

// -------------------- Validation --------------------

/// Validates the OpenAPI metadata associated with a registered operation.
pub(crate) fn validate_operation(
    path: &str,
    metadata: &OpenApiMetadata,
    operation_ids: &mut HashSet<String>,
) -> Result<(), OpenApiError> {
    if let Some(operation_id) = &metadata.operation_id {
        if !operation_ids.insert(operation_id.clone()) {
            return Err(OpenApiError::DuplicateOperationId(operation_id.clone()));
        }
    }

    let mut parameters = HashSet::new();

    for parameter in &metadata.parameters {
        let location = match parameter.parameter_in {
            ParameterIn::Query => "query",
            ParameterIn::Header => "header",
            ParameterIn::Path => "path",
            ParameterIn::Cookie => "cookie",
            ParameterIn::QueryString => "query",
        }
        .to_string();

        if !parameters.insert((location.clone(), parameter.name.clone())) {
            return Err(OpenApiError::DuplicateParameter {
                path: path.to_string(),
                name: parameter.name.clone(),
                location,
            });
        }
    }

    let documented_path_parameters: HashSet<&str> = metadata
        .parameters
        .iter()
        .filter(|parameter| parameter.parameter_in == ParameterIn::Path)
        .map(|parameter| parameter.name.as_str())
        .collect();

    for parameter in path_parameters(path) {
        if !documented_path_parameters.contains(parameter) {
            return Err(OpenApiError::MissingPathParameter {
                path: path.to_string(),
                parameter: parameter.to_string(),
            });
        }
    }

    let mut response_statuses = HashSet::new();

    for response in &metadata.responses {
        let status = response.status.as_u16();

        if !response_statuses.insert(status) {
            return Err(OpenApiError::DuplicateResponseStatus {
                path: path.to_string(),
                status,
            });
        }
    }

    Ok(())
}

/// Extracts parameter names from a route path containing `{parameter}`
/// placeholders.
fn path_parameters(path: &str) -> Vec<&str> {
    let mut parameters = Vec::new();
    let mut remaining = path;

    while let Some(start) = remaining.find('{') {
        let after_start = &remaining[start + 1..];

        let Some(end) = after_start.find('}') else {
            break;
        };

        parameters.push(&after_start[..end]);
        remaining = &after_start[end + 1..];
    }

    parameters
}

// -------------------- Operation --------------------

/// Builds an OpenAPI operation object from endpoint metadata.
pub(crate) fn openapi_operation(metadata: &OpenApiMetadata) -> Result<Value, OpenApiError> {
    let mut operation = Map::new();

    if let Some(operation_id) = &metadata.operation_id {
        operation.insert("operationId".into(), json!(operation_id));
    }

    if let Some(summary) = &metadata.summary {
        operation.insert("summary".into(), json!(summary));
    }

    if let Some(description) = &metadata.description {
        operation.insert("description".into(), json!(description));
    }

    if !metadata.tags.is_empty() {
        operation.insert("tags".into(), json!(metadata.tags));
    }

    operation.insert("deprecated".into(), json!(metadata.deprecated));

    // ----- Parameters

    if !metadata.parameters.is_empty() {
        operation.insert(
            "parameters".into(),
            serde_json::to_value(&metadata.parameters)?,
        );
    }

    // ----- Request Body

    if let Some(request_body) = &metadata.request_body {
        let mut body = Map::new();

        if let Some(description) = &request_body.description {
            body.insert("description".into(), json!(description));
        }

        body.insert("required".into(), json!(request_body.required));
        body.insert("content".into(), openapi_content(&request_body.content)?);

        operation.insert("requestBody".into(), Value::Object(body));
    }

    // ----- Responses

    let mut responses = Map::new();

    for response in &metadata.responses {
        responses.insert(
            response.status.as_u16().to_string(),
            openapi_response(response)?,
        );
    }

    // OpenAPI requires every operation to define at least one response.
    if responses.is_empty() {
        responses.insert(
            "200".into(),
            json!({
                "description": "Success"
            }),
        );
    }

    operation.insert("responses".into(), Value::Object(responses));

    // ----- Security

    if let Some(security) = &metadata.security {
        operation.insert("security".into(), serde_json::to_value(security)?);
    }

    // ----- Servers

    if let Some(servers) = &metadata.servers {
        operation.insert("servers".into(), serde_json::to_value(servers)?);
    }

    // ----- External Documentation

    if let Some(external_docs) = &metadata.external_docs {
        operation.insert("externalDocs".into(), serde_json::to_value(external_docs)?);
    }

    Ok(Value::Object(operation))
}

// -------------------- Response --------------------

/// Builds an OpenAPI response object from response metadata.
pub(crate) fn openapi_response(response: &Response) -> Result<Value, OpenApiError> {
    let mut value = Map::new();

    value.insert("description".into(), json!(response.description));

    if !response.content.is_empty() {
        value.insert("content".into(), openapi_content(&response.content)?);
    }

    Ok(Value::Object(value))
}

// -------------------- Content --------------------

/// Builds an OpenAPI content object from a list of content definitions.
pub(crate) fn openapi_content(content: &[Content]) -> Result<Value, OpenApiError> {
    let mut contents = Map::new();

    for item in content {
        let mut media_type = Map::new();

        if let Some(schema) = &item.schema {
            media_type.insert("schema".into(), serde_json::to_value(schema)?);
        }

        contents.insert(item.content_type.clone(), Value::Object(media_type));
    }

    Ok(Value::Object(contents))
}
