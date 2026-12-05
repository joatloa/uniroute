use std::{
    future::{Ready, ready},
    ops::{Deref, DerefMut},
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

/// An extractor for URL query parameters.
///
/// Query parameters are deserialized into `T` using [`serde_urlencoded`].
/// The target type must implement [`serde::de::DeserializeOwned`].
///
/// `QueryParams<T>` implements [`Deref`] and [`DerefMut`], allowing direct
/// access to the deserialized value.
///
/// # Example
///
/// ```
/// use serde::Deserialize;
/// use uniroute::{Endpoint, QueryParams};
///
/// #[derive(Deserialize)]
/// struct Pagination {
///     page: u32,
///     limit: u32,
/// }
///
/// let endpoint = Endpoint::path("/users")
///     .handler(|query: QueryParams<Pagination>| async move {
///         format!("Page {}, limit {}", query.page, query.limit)
///     });
/// ```
///
/// For a request such as `/users?page=2&limit=10`, the query parameters
/// are deserialized into the corresponding fields of `T`.
///
/// # Errors
///
/// Extraction fails if the query string cannot be deserialized into the
/// target type.
pub struct QueryParams<T>(pub T);

impl<T> Deref for QueryParams<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for QueryParams<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// ----- Extract

impl<T> Extract for QueryParams<T>
where
    T: serde::de::DeserializeOwned,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let query = req.query_string();

        ready(
            serde_urlencoded::from_str(query)
                .map(QueryParams)
                .map_err(|err| UnirouteError::Extractor(Box::new(err))),
        )
    }
}
