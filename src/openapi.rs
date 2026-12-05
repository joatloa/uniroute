use std::collections::HashSet;

use serde_json::{Map, Value, json};
use thiserror::Error;
use utoipa::openapi::{
    Components, ExternalDocs, Info, OpenApi, OpenApiVersion, Paths, Server, Tag, path::ParameterIn,
    security::SecurityRequirement,
};

use crate::endpoint::{Content, OpenApiMetadata, Response, UtoipaPathMetadata};

// -------------------- Configuration --------------------

/// Document-level configuration for generated OpenAPI documents.
#[derive(Clone)]
pub struct OpenApiConfig {
    /// Title used in the generated OpenAPI document.
    pub title: String,

    /// Version used in the generated OpenAPI document.
    pub document_version: String,

    /// Path serving the Scalar API reference page.
    pub reference_path: Option<String>,

    /// Path serving the generated OpenAPI JSON document.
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
    if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    }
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

    /// Two operations use the same path and HTTP method.
    #[error("duplicate OpenAPI operation `{method}` for path `{path}`")]
    DuplicateOperation {
        /// The route path containing the duplicate operation.
        path: String,

        /// The duplicated HTTP method.
        method: String,
    },

    /// Two components use the same name but have different definitions.
    #[error("conflicting OpenAPI component `{name}` in `{category}`")]
    DuplicateComponent {
        /// The component category.
        category: String,

        /// The component name.
        name: String,
    },

    /// The supplied OpenAPI document has an invalid structure.
    #[error("invalid OpenAPI document: {0}")]
    InvalidDocument(String),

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
        "QUERY" => Some("query"),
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
            ParameterIn::Query | ParameterIn::QueryString => "query",
            ParameterIn::Header => "header",
            ParameterIn::Path => "path",
            ParameterIn::Cookie => "cookie",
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

// -------------------- Generation --------------------

/// Generates an OpenAPI document from manual metadata, Utoipa operations,
/// an optional imported document, and document-level configuration.
pub(crate) fn generate_openapi(
    operations: &[(String, http::Method, OpenApiMetadata)],
    utoipa_paths: &[UtoipaPathMetadata],
    imported_document: Option<&OpenApi>,
    config: Option<&OpenApiConfig>,
    title: String,
    version: String,
) -> Result<OpenApi, OpenApiError> {
    // ----- Initialize Document

    let mut document = if let Some(imported_document) = imported_document {
        serde_json::to_value(imported_document)?
    } else {
        let paths = serde_json::from_value::<Paths>(Value::Object(Map::new()))?;

        serde_json::to_value(OpenApi::new(Info::new(title, version), paths))?
    };

    // ----- Collect Existing Operation IDs

    let mut operation_ids = HashSet::new();

    if let Some(paths) = document.get("paths").and_then(Value::as_object) {
        collect_operation_ids(paths, &mut operation_ids)?;
    }

    // ----- Collect Utoipa Schemas

    for utoipa_path in utoipa_paths {
        for (name, schema) in (utoipa_path.schemas)()? {
            merge_component_entry(&mut document, "schemas", &name, schema)?;
        }
    }

    // ----- Get Mutable Paths

    let document_object = document
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument("document root must be an object".into()))?;

    let paths = document_object
        .entry("paths")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument("`paths` must be an object".into()))?;

    // ----- Merge Manual Operations

    for (path, method, metadata) in operations {
        let Some(method_name) = openapi_method_name(method) else {
            continue;
        };

        validate_operation(path, metadata, &mut operation_ids)?;

        let operation = openapi_operation(metadata)?;

        merge_operation(paths, path, method_name, operation)?;
    }

    // ----- Merge Utoipa Operations

    for utoipa_path in utoipa_paths {
        let operation = (utoipa_path.operation)()?;

        for method in &utoipa_path.methods {
            let Some(method_name) = openapi_method_name(method) else {
                continue;
            };

            if let Some(operation_id) = operation.get("operationId").and_then(Value::as_str) {
                if !operation_ids.insert(operation_id.to_string()) {
                    return Err(OpenApiError::DuplicateOperationId(operation_id.to_string()));
                }
            }

            merge_operation(paths, &utoipa_path.path, method_name, operation.clone())?;
        }
    }

    // ----- Apply Document Configuration

    if let Some(config) = config {
        apply_config(&mut document, config)?;
    }

    // ----- Deserialize Document

    Ok(serde_json::from_value(document)?)
}

// -------------------- Document Merging --------------------

fn collect_operation_ids(
    paths: &Map<String, Value>,
    operation_ids: &mut HashSet<String>,
) -> Result<(), OpenApiError> {
    const METHODS: &[&str] = &[
        "get", "post", "put", "delete", "options", "head", "patch", "trace", "query",
    ];

    for path_item in paths.values() {
        let Some(path_item) = path_item.as_object() else {
            continue;
        };

        for method in METHODS {
            let Some(operation) = path_item.get(*method) else {
                continue;
            };

            let Some(operation_id) = operation.get("operationId").and_then(Value::as_str) else {
                continue;
            };

            if !operation_ids.insert(operation_id.to_string()) {
                return Err(OpenApiError::DuplicateOperationId(operation_id.to_string()));
            }
        }
    }

    Ok(())
}

fn merge_operation(
    paths: &mut Map<String, Value>,
    path: &str,
    method: &str,
    operation: Value,
) -> Result<(), OpenApiError> {
    let path_item = paths
        .entry(path.to_string())
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| {
            OpenApiError::InvalidDocument(format!("path item `{path}` must be an object"))
        })?;

    if path_item.contains_key(method) {
        return Err(OpenApiError::DuplicateOperation {
            path: path.to_string(),
            method: method.to_string(),
        });
    }

    path_item.insert(method.to_string(), operation);

    Ok(())
}

fn merge_component_entry(
    document: &mut Value,
    category: &str,
    name: &str,
    value: Value,
) -> Result<(), OpenApiError> {
    let root = document
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument("document root must be an object".into()))?;

    let components = root
        .entry("components")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument("`components` must be an object".into()))?;

    let entries = components
        .entry(category.to_string())
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| {
            OpenApiError::InvalidDocument(format!(
                "component category `{category}` must be an object"
            ))
        })?;

    if let Some(existing) = entries.get(name) {
        if existing == &value {
            return Ok(());
        }

        return Err(OpenApiError::DuplicateComponent {
            category: category.to_string(),
            name: name.to_string(),
        });
    }

    entries.insert(name.to_string(), value);

    Ok(())
}

fn merge_components(document: &mut Value, additions: &Components) -> Result<(), OpenApiError> {
    let additions = serde_json::to_value(additions)?;

    let additions = additions
        .as_object()
        .ok_or_else(|| OpenApiError::InvalidDocument("components must be an object".into()))?;

    for (category, entries) in additions {
        let Some(entries) = entries.as_object() else {
            continue;
        };

        for (name, value) in entries {
            merge_component_entry(document, category, name, value.clone())?;
        }
    }

    Ok(())
}

fn apply_config(document: &mut Value, config: &OpenApiConfig) -> Result<(), OpenApiError> {
    let root = document
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument("document root must be an object".into()))?;

    if let Some(version) = &config.version {
        root.insert("openapi".into(), serde_json::to_value(version)?);
    }

    if let Some(servers) = &config.servers {
        root.insert("servers".into(), serde_json::to_value(servers)?);
    }

    if let Some(components) = &config.components {
        merge_components(document, components)?;
    }

    let root = document
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument("document root must be an object".into()))?;

    if let Some(security) = &config.security {
        root.insert("security".into(), serde_json::to_value(security)?);
    }

    if let Some(tags) = &config.tags {
        root.insert("tags".into(), serde_json::to_value(tags)?);
    }

    if let Some(external_docs) = &config.external_docs {
        root.insert("externalDocs".into(), serde_json::to_value(external_docs)?);
    }

    if let Some(dialect) = &config.json_schema_dialect {
        root.insert("jsonSchemaDialect".into(), json!(dialect));
    }

    if let Some(self_uri) = &config.self_uri {
        root.insert("$self".into(), json!(self_uri));
    }

    Ok(())
}
