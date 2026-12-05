use std::{
    future::{Ready, ready},
    ops::{Deref, DerefMut},
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

/// An extractor for request extensions.
///
/// Request extensions provide a way to store and retrieve typed data associated
/// with an individual request.
///
/// Extracting `Extension<T>` clones the stored value. Therefore, `T` must
/// implement [`Clone`].
///
/// `Extension<T>` implements [`Deref`] and [`DerefMut`], allowing direct access
/// to the wrapped value.
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, Extension};
///
/// #[derive(Clone)]
/// struct User {
///     id: u64,
/// }
///
/// let endpoint = Endpoint::path("/")
///     .handler(|user: Extension<User>| async move {
///         format!("User ID: {}", user.id)
///     });
/// ```
pub struct Extension<T>(pub T);

impl<T> Deref for Extension<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for Extension<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// ----- Extract

impl<T> Extract for Extension<T>
where
    T: Clone + Send + Sync + 'static,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(
            req.extensions()
                .get::<T>()
                .cloned()
                .map(Extension)
                .ok_or_else(|| {
                    UnirouteError::Extractor(Box::new(std::io::Error::other(
                        "Request extension not found",
                    )))
                }),
        )
    }
}
