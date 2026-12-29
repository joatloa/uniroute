//! Merging of every documentation source into one document.

use std::collections::HashSet;

use http::Method;
use serde_json::{Map, Value};
use utoipa::openapi::{Info, OpenApi, Paths};

use crate::openapi::{
    OpenApiConfig, OpenApiError, OpenApiMetadata,
    endpoint::UtoipaOperation,
    operation::{PathTemplate, insert_some, render_operation, validate_operation},
    router::Registered,
};

// -------------------- Constants --------------------

/// The HTTP methods that OpenAPI supports, with their keys in a path item.
const METHODS: [(&str, &str); 9] = [
    ("GET", "get"),
    ("POST", "post"),
    ("PUT", "put"),
    ("DELETE", "delete"),
    ("OPTIONS", "options"),
    ("HEAD", "head"),
    ("PATCH", "patch"),
    ("TRACE", "trace"),
    ("QUERY", "query"),
];

// -------------------- Builder --------------------

/// Builds a document by merging operations, components and configuration.
///
/// The document is edited as JSON, so that manual, generated and imported
/// definitions are all merged in the same way.
pub(super) struct DocumentBuilder {
    root: Map<String, Value>,

    /// The operation IDs in use, which have to be unique.
    operation_ids: HashSet<String>,
}

impl DocumentBuilder {
    /// Starts from the imported document, or from an empty one with the
    /// supplied title and version.
    pub(super) fn new(
        imported: Option<&OpenApi>,
        title: &str,
        version: &str,
    ) -> Result<Self, OpenApiError> {
        // ----- Initial document
        let document = match imported {
            Some(document) => serde_json::to_value(document)?,
            None => serde_json::to_value(OpenApi::new(Info::new(title, version), Paths::new()))?,
        };

        let Value::Object(root) = document else {
            return Err(OpenApiError::InvalidDocument(
                "document root must be an object".into(),
            ));
        };

        let mut builder = Self {
            root,
            operation_ids: HashSet::new(),
        };

        // ----- Existing operation IDs
        let path_items: Vec<Value> = child_object(&mut builder.root, "paths", "`paths`")?
            .values()
            .cloned()
            .collect();

        for path_item in &path_items {
            for (_, key) in METHODS {
                if let Some(operation) = path_item.get(key) {
                    builder.add_operation_id(operation)?;
                }
            }
        }

        Ok(builder)
    }

    // ----- Operations

    /// Adds a manually documented operation for each of its methods.
    pub(super) fn add_manual(
        &mut self,
        entry: &Registered<OpenApiMetadata>,
    ) -> Result<(), OpenApiError> {
        // Such an operation is left out of the document, so it may be incomplete.
        if !entry
            .methods
            .iter()
            .any(|method| method_key(method).is_some())
        {
            return Ok(());
        }

        validate_operation(&entry.path, &entry.operation)?;

        self.add_operation(
            &entry.path,
            &entry.methods,
            render_operation(&entry.operation)?,
        )
    }

    /// Adds a Utoipa operation for each of its methods.
    pub(super) fn add_utoipa(
        &mut self,
        entry: &Registered<UtoipaOperation>,
    ) -> Result<(), OpenApiError> {
        self.add_operation(&entry.path, &entry.methods, (entry.operation.operation)()?)
    }

    /// Adds an operation for each method, skipping those OpenAPI lacks.
    fn add_operation(
        &mut self,
        path: &str,
        methods: &[Method],
        operation: Value,
    ) -> Result<(), OpenApiError> {
        let path = &PathTemplate::parse(path).path;

        for key in methods.iter().filter_map(method_key) {
            self.add_operation_id(&operation)?;

            let paths = child_object(&mut self.root, "paths", "`paths`")?;
            let path_item = child_object(paths, path, &format!("path item `{path}`"))?;

            if path_item.contains_key(key) {
                return Err(OpenApiError::DuplicateOperation {
                    path: path.to_owned(),
                    method: key.to_owned(),
                });
            }

            path_item.insert(key.to_owned(), operation.clone());
        }

        Ok(())
    }

    /// Records the ID of an operation, if it has one.
    fn add_operation_id(&mut self, operation: &Value) -> Result<(), OpenApiError> {
        let Some(id) = operation.get("operationId").and_then(Value::as_str) else {
            return Ok(());
        };

        if !self.operation_ids.insert(id.to_owned()) {
            return Err(OpenApiError::DuplicateOperationId(id.to_owned()));
        }

        Ok(())
    }

    // ----- Components

    /// Adds reusable schemas.
    pub(super) fn add_schemas(
        &mut self,
        schemas: Vec<(String, Value)>,
    ) -> Result<(), OpenApiError> {
        for (name, schema) in schemas {
            self.add_component("schemas", &name, schema)?;
        }

        Ok(())
    }

    /// Adds a reusable component. An identical existing one is accepted.
    fn add_component(
        &mut self,
        category: &str,
        name: &str,
        value: Value,
    ) -> Result<(), OpenApiError> {
        let components = child_object(&mut self.root, "components", "`components`")?;
        let entries = child_object(
            components,
            category,
            &format!("component category `{category}`"),
        )?;

        match entries.get(name) {
            Some(existing) if *existing == value => {}
            Some(_) => {
                return Err(OpenApiError::DuplicateComponent {
                    category: category.to_owned(),
                    name: name.to_owned(),
                });
            }
            None => {
                entries.insert(name.to_owned(), value);
            }
        }

        Ok(())
    }

    // ----- Configuration

    /// Applies the document-level configuration.
    ///
    /// Components are merged. Every other configured value replaces the one in
    /// the document.
    pub(super) fn apply_config(&mut self, config: &OpenApiConfig) -> Result<(), OpenApiError> {
        // ----- Components
        if let Some(components) = &config.components {
            let Value::Object(categories) = serde_json::to_value(components)? else {
                return Err(OpenApiError::InvalidDocument(
                    "components must be an object".into(),
                ));
            };

            for (category, entries) in categories {
                let Value::Object(entries) = entries else {
                    continue;
                };

                for (name, value) in entries {
                    self.add_component(&category, &name, value)?;
                }
            }
        }

        // ----- Document fields
        let root = &mut self.root;

        insert_some(root, "openapi", &config.version)?;
        insert_some(root, "servers", &config.servers)?;
        insert_some(root, "security", &config.security)?;
        insert_some(root, "tags", &config.tags)?;
        insert_some(root, "externalDocs", &config.external_docs)?;
        insert_some(root, "jsonSchemaDialect", &config.json_schema_dialect)?;
        insert_some(root, "$self", &config.self_uri)?;

        Ok(())
    }

    // ----- Result

    /// Converts the merged JSON into a typed document.
    pub(super) fn finish(self) -> Result<OpenApi, OpenApiError> {
        Ok(serde_json::from_value(Value::Object(self.root))?)
    }
}

// -------------------- Helpers --------------------

/// The key of a method in a path item, or `None` if OpenAPI does not support it.
fn method_key(method: &Method) -> Option<&'static str> {
    METHODS
        .iter()
        .find(|(name, _)| *name == method.as_str())
        .map(|(_, key)| *key)
}

/// The object stored under `key`, created if it is missing.
///
/// `description` names the object in the error for a value of another type.
fn child_object<'a>(
    parent: &'a mut Map<String, Value>,
    key: &str,
    description: &str,
) -> Result<&'a mut Map<String, Value>, OpenApiError> {
    parent
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| OpenApiError::InvalidDocument(format!("{description} must be an object")))
}
