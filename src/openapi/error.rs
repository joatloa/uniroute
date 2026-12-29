//! Errors reported while generating a document.

use thiserror::Error;

// -------------------- Errors --------------------

/// An error encountered while validating, generating, or merging
/// an OpenAPI document.
///
/// These errors can occur when endpoint metadata is inconsistent,
/// when multiple operations or components conflict, or when metadata
/// cannot be serialized into the OpenAPI document.
///
/// # Variants
///
/// - [`Serialization`](Self::Serialization) indicates a serialization failure.
/// - [`DuplicateOperationId`](Self::DuplicateOperationId) indicates that
///   multiple operations use the same operation ID.
/// - [`DuplicateOperation`](Self::DuplicateOperation) indicates that
///   multiple operations use the same path and HTTP method.
/// - [`DuplicateComponent`](Self::DuplicateComponent) indicates conflicting
///   definitions for a reusable component.
/// - [`InvalidDocument`](Self::InvalidDocument) indicates an invalid
///   document structure.
/// - [`DuplicateParameter`](Self::DuplicateParameter) indicates that an
///   operation declares the same parameter more than once.
/// - [`MissingPathParameter`](Self::MissingPathParameter) indicates that a
///   path template parameter is not documented.
/// - [`DuplicateResponseStatus`](Self::DuplicateResponseStatus) indicates
///   that an operation declares the same response status more than once.
#[derive(Debug, Error)]
pub enum OpenApiError {
    /// An OpenAPI metadata value could not be serialized.
    ///
    /// This can occur when converting metadata or Utoipa-generated
    /// definitions into JSON values.
    #[error("failed to serialize OpenAPI metadata: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Two operations use the same operation ID.
    ///
    /// Operation IDs must be unique across the generated document,
    /// including operations from imported documents and Utoipa metadata.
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
    ///
    /// Identical definitions are allowed when merging components.
    #[error("conflicting OpenAPI component `{name}` in `{category}`")]
    DuplicateComponent {
        /// The component category.
        category: String,

        /// The component name.
        name: String,
    },

    /// The supplied OpenAPI document has an invalid structure.
    ///
    /// This can occur when an expected object, such as the document root,
    /// `paths`, or `components`, has an incompatible JSON structure.
    #[error("invalid OpenAPI document: {0}")]
    InvalidDocument(String),

    /// An operation declares the same parameter more than once.
    ///
    /// Parameters are considered duplicates when they have the same name
    /// and location.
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
    ///
    /// Every parameter declared in a route path, such as `{id}`, must
    /// also be documented as a path parameter in the operation metadata.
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
