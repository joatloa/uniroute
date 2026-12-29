//! Validation and rendering of a manually documented operation.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value, json};
use utoipa::openapi::path::ParameterIn;

use crate::openapi::{Content, OpenApiError, OpenApiMetadata, Response};

// -------------------- Validation --------------------

/// Validates the metadata of an operation on its own.
///
/// # Errors
///
/// Returns an [`OpenApiError`] when a parameter is declared twice at the same
/// location, a parameter of the path template is not documented, or a response
/// status is declared twice.
pub(super) fn validate_operation(
    path: &str,
    metadata: &OpenApiMetadata,
) -> Result<(), OpenApiError> {
    // ----- Duplicate parameters
    let mut parameters = HashSet::new();

    for parameter in &metadata.parameters {
        let location = match parameter.parameter_in {
            ParameterIn::Query | ParameterIn::QueryString => "query",
            ParameterIn::Header => "header",
            ParameterIn::Path => "path",
            ParameterIn::Cookie => "cookie",
        };

        if !parameters.insert((location, parameter.name.as_str())) {
            return Err(OpenApiError::DuplicateParameter {
                path: path.to_owned(),
                name: parameter.name.clone(),
                location: location.to_owned(),
            });
        }
    }

    // ----- Path parameters
    for parameter in PathTemplate::parse(path).parameters {
        if !parameters.contains(&("path", parameter)) {
            return Err(OpenApiError::MissingPathParameter {
                path: path.to_owned(),
                parameter: parameter.to_owned(),
            });
        }
    }

    // ----- Duplicate responses
    let mut statuses = HashSet::new();

    for response in &metadata.responses {
        if !statuses.insert(response.status) {
            return Err(OpenApiError::DuplicateResponseStatus {
                path: path.to_owned(),
                status: response.status.as_u16(),
            });
        }
    }

    Ok(())
}

// -------------------- Path Template --------------------

/// A route pattern in the syntax of OpenAPI.
pub(super) struct PathTemplate<'a> {
    /// The key of the path item.
    pub(super) path: String,

    /// The names of the parameters in the path.
    parameters: Vec<&'a str>,
}

impl<'a> PathTemplate<'a> {
    /// Converts the parts of the route syntax that OpenAPI does not have.
    ///
    /// A catch-all parameter such as `{*path}` becomes `{path}`. The literal
    /// braces written as `{{` and `}}` are percent-encoded, since a brace in the
    /// document always belongs to a parameter.
    pub(super) fn parse(pattern: &'a str) -> Self {
        let mut template = Self {
            path: String::with_capacity(pattern.len()),
            parameters: Vec::new(),
        };
        let mut remaining = pattern;

        while let Some(position) = remaining.find(['{', '}']) {
            // ----- Literal text
            let (literal, braces) = remaining.split_at(position);
            template.path.push_str(literal);

            // ----- Escaped braces
            if let Some(rest) = braces.strip_prefix("{{") {
                template.path.push_str("%7B");
                remaining = rest;
                continue;
            }

            if let Some(rest) = braces.strip_prefix("}}") {
                template.path.push_str("%7D");
                remaining = rest;
                continue;
            }

            // ----- Parameter
            // The router has already rejected unpaired braces.
            let Some((name, rest)) = braces[1..].split_once('}') else {
                remaining = braces;
                break;
            };
            let name = name.strip_prefix('*').unwrap_or(name);

            template.path.push('{');
            template.path.push_str(name);
            template.path.push('}');
            template.parameters.push(name);
            remaining = rest;
        }

        template.path.push_str(remaining);
        template
    }
}

// -------------------- Rendering --------------------

/// Renders the metadata as an OpenAPI operation object.
///
/// Without documented responses, a `200` response with the description
/// `Success` is added.
pub(super) fn render_operation(metadata: &OpenApiMetadata) -> Result<Value, OpenApiError> {
    let mut operation = Map::new();

    // ----- Description
    insert_some(&mut operation, "operationId", &metadata.operation_id)?;
    insert_some(&mut operation, "summary", &metadata.summary)?;
    insert_some(&mut operation, "description", &metadata.description)?;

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

    // ----- Request body
    if let Some(request_body) = &metadata.request_body {
        let mut body = Map::new();

        insert_some(&mut body, "description", &request_body.description)?;
        body.insert("required".into(), json!(request_body.required));
        body.insert("content".into(), render_content(&request_body.content)?);

        operation.insert("requestBody".into(), Value::Object(body));
    }

    // ----- Responses
    let mut responses = Map::new();

    for response in &metadata.responses {
        responses.insert(
            response.status.as_u16().to_string(),
            render_response(response)?,
        );
    }

    if responses.is_empty() {
        responses.insert("200".into(), json!({ "description": "Success" }));
    }

    operation.insert("responses".into(), Value::Object(responses));

    // ----- Overrides
    insert_some(&mut operation, "security", &metadata.security)?;
    insert_some(&mut operation, "servers", &metadata.servers)?;
    insert_some(&mut operation, "externalDocs", &metadata.external_docs)?;

    Ok(Value::Object(operation))
}

/// Renders an OpenAPI response object.
fn render_response(response: &Response) -> Result<Value, OpenApiError> {
    let mut value = Map::new();
    value.insert("description".into(), json!(response.description));

    if !response.content.is_empty() {
        value.insert("content".into(), render_content(&response.content)?);
    }

    Ok(Value::Object(value))
}

/// Renders an OpenAPI content object, which is keyed by media type.
fn render_content(content: &[Content]) -> Result<Value, OpenApiError> {
    let mut contents = Map::new();

    for item in content {
        let mut media_type = Map::new();
        insert_some(&mut media_type, "schema", &item.schema)?;

        contents.insert(item.content_type.clone(), Value::Object(media_type));
    }

    Ok(Value::Object(contents))
}

// -------------------- Helpers --------------------

/// Inserts the serialized value, if there is one.
pub(super) fn insert_some<T: Serialize>(
    object: &mut Map<String, Value>,
    key: &str,
    value: &Option<T>,
) -> Result<(), OpenApiError> {
    if let Some(value) = value {
        object.insert(key.to_owned(), serde_json::to_value(value)?);
    }

    Ok(())
}
