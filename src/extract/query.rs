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
/// `Query<T>` implements [`Deref`] and [`DerefMut`], allowing direct
/// access to the deserialized value.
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
/// For a request such as `/users?page=2&limit=10`, the query parameters
/// are deserialized into the corresponding fields of `T`.
///
/// # Errors
///
/// Extraction fails if the query string cannot be deserialized into the
/// target type.
pub struct Query<T>(pub T);

impl<T> Deref for Query<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for Query<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// ----- Extract

impl<T> Extract for Query<T>
where
    T: serde::de::DeserializeOwned,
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
