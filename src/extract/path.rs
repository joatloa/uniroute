use std::{
    future::{Ready, ready},
    ops::{Deref, DerefMut},
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

// -------------------- Path --------------------

/// Extracts and deserializes route path parameters.
///
/// `Path<T>` obtains the parameters captured by the matched route and
/// deserializes them into `T` using [`serde_urlencoded`]. The parameters are
/// percent-decoded, so `/users/ada%20l` captures `ada l`.
///
/// The target type must implement [`serde::de::DeserializeOwned`].
/// This allows the extracted value to own its data rather than borrow
/// from the request.
///
/// `Path<T>` implements [`Deref`] and [`DerefMut`], allowing direct
/// access to the deserialized value.
///
/// # Example
///
/// ```
/// use serde::Deserialize;
/// use uniroute::{Endpoint, extract::Path};
///
/// #[derive(Deserialize)]
/// struct UserPath {
///     id: u64,
/// }
///
/// let endpoint = Endpoint::path("/users/{id}")
///     .handler(|path: Path<UserPath>| async move {
///         format!("User ID: {}", path.id)
///     });
/// ```
///
/// For a request matching `/users/42`, the captured `id` parameter is
/// deserialized into the corresponding field of `T`.
///
/// # Errors
///
/// Extraction fails if the captured path parameters cannot be converted
/// into a form accepted by `serde_urlencoded`, or if they cannot be
/// deserialized into `T`. These failures are returned as
/// [`UnirouteError::Extractor`].
pub struct Path<T>(
    /// The owned value deserialized from the matched route parameters.
    pub T,
);

impl<T> Path<T> {
    /// Consumes the wrapper and returns the owned path-parameter value.
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Provides shared access to the deserialized path parameters.
impl<T> Deref for Path<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Provides mutable access to the deserialized path parameters.
impl<T> DerefMut for Path<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// -------------------- Extract --------------------

/// Deserializes the matched route's path parameters into `Path<T>`.
impl<T> Extract for Path<T>
where
    T: serde::de::DeserializeOwned + Send,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let params = req.match_info();

        let result = serde_urlencoded::to_string(&*params)
            .map_err(|err| UnirouteError::Extractor(Box::new(err)))
            .and_then(|query| {
                serde_urlencoded::from_str::<T>(&query)
                    .map(Path)
                    .map_err(|err| UnirouteError::Extractor(Box::new(err)))
            });

        ready(result)
    }
}
