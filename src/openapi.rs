use http::Method;
use serde_json::{Map, Value, json};

use crate::endpoint::{Content, OpenApiMetadata, Response};

// -------------------- HTTP Methods --------------------

pub(crate) fn openapi_method_name(method: &Method) -> Option<&'static str> {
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

// -------------------- Operation --------------------

pub(crate) fn openapi_operation(metadata: &OpenApiMetadata) -> Result<Value, serde_json::Error> {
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

    // OpenAPI requires every operation to define responses.
    if responses.is_empty() {
        responses.insert(
            "200".into(),
            json!({
                "description": "Success"
            }),
        );
    }

    operation.insert("responses".into(), Value::Object(responses));

    Ok(Value::Object(operation))
}

// -------------------- Response --------------------

pub(crate) fn openapi_response(response: &Response) -> Result<Value, serde_json::Error> {
    let mut value = Map::new();

    value.insert("description".into(), json!(response.description));

    if !response.content.is_empty() {
        value.insert("content".into(), openapi_content(&response.content)?);
    }

    Ok(Value::Object(value))
}

// -------------------- Content --------------------

pub(crate) fn openapi_content(content: &[Content]) -> Result<Value, serde_json::Error> {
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
