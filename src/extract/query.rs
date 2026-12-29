use std::{
    future::{Ready, ready},
    ops::{Deref, DerefMut},
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

// -------------------- Query --------------------

/// Extracts and deserializes URL query parameters.
///
/// `Query<T>` reads the query string from the request URI and deserializes
/// it into `T` using [`serde_urlencoded`].
///
/// The target type must implement [`serde::de::DeserializeOwned`], allowing
/// the extracted value to own its data rather than borrow from the request.
///
/// `Query<T>` implements [`Deref`] and [`DerefMut`], allowing direct access
/// to the deserialized value.
///
/// # Example
///
/// ```
/// use serde::Deserialize;
/// use uniroute::{Endpoint, extract::Query};
///
/// #[derive(Deserialize)]
/// struct Pagination {
///     page: u32,
///     limit: u32,
/// }
///
/// let endpoint = Endpoint::path("/users")
///     .handler(|query: Query<Pagination>| async move {
///         format!("Page {}, limit {}", query.page, query.limit)
///     });
/// ```
///
/// For a request such as `/users?page=2&limit=10`, the query string is
/// deserialized into the corresponding fields of `T`.
///
/// # Errors
///
/// Extraction fails if the query string cannot be deserialized into `T`.
/// These failures are returned as [`UnirouteError::Extractor`].
///
/// # Notes
///
/// This extractor reads only the query string from the request URI.
/// It does not consume or inspect the request body.
pub struct Query<T>(
    /// The owned value deserialized from the request query string.
    pub T,
);

impl<T> Query<T> {
    /// Consumes the wrapper and returns the owned query-parameter value.
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Provides shared access to the deserialized query parameters.
impl<T> Deref for Query<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Provides mutable access to the deserialized query parameters.
impl<T> DerefMut for Query<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// -------------------- Extract --------------------

/// Deserializes the request query string into `Query<T>`.
impl<T> Extract for Query<T>
where
    T: serde::de::DeserializeOwned + Send,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let query = req.query_string();

        ready(
            serde_urlencoded::from_str(query)
                .map(Query)
                .map_err(|err| UnirouteError::Extractor(Box::new(err))),
        )
    }
}
