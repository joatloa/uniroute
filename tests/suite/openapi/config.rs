use uniroute::{
    ExternalDocs, OpenApiConfig, OpenApiVersion, Router, SecurityRequirement, Server, Tag,
};

use super::generate;

// -------------------- Document Fields --------------------

#[test]
fn applies_document_configuration() {
    // ----- Setup
    let router = Router::new().openapi_config(OpenApiConfig {
        servers: Some(vec![Server::new("https://example.com")]),
        tags: Some(vec![Tag::new("todos")]),
        security: Some(vec![SecurityRequirement::new("token", ["read"])]),
        ..Default::default()
    });

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert_eq!(value["servers"][0]["url"], "https://example.com");
    assert_eq!(value["tags"][0]["name"], "todos");
    assert_eq!(value["security"][0]["token"][0], "read");
}

#[test]
fn applies_specification_settings() {
    // ----- Setup
    let router = Router::new().openapi_config(OpenApiConfig {
        version: Some(OpenApiVersion::Version32),
        external_docs: Some(ExternalDocs::new("https://docs.example")),
        json_schema_dialect: Some("https://dialect.example".into()),
        self_uri: Some("https://self.example".into()),
        ..Default::default()
    });

    // ----- Generate OpenAPI document
    let value = generate(&router);

    // ----- Verify Document
    assert_eq!(value["openapi"], "3.2.0");
    assert_eq!(value["externalDocs"]["url"], "https://docs.example");
    assert_eq!(value["jsonSchemaDialect"], "https://dialect.example");
    assert_eq!(value["$self"], "https://self.example");
}

// -------------------- Built-in Paths --------------------

#[test]
fn paths_get_a_leading_slash() {
    // ----- Setup
    let config = OpenApiConfig::default()
        .reference_path("docs")
        .json_path("/docs.json");

    // ----- Verify Paths
    assert_eq!(config.reference_path.as_deref(), Some("/docs"));
    assert_eq!(config.json_path.as_deref(), Some("/docs.json"));
}
