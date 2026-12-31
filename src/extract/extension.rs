use std::{
    future::{Ready, ready},
    ops::{Deref, DerefMut},
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

// -------------------- Extension --------------------

/// Extracts a typed value from the request's extensions.
///
/// Request extensions store typed values associated with an individual
/// request. They are useful for sharing request-specific information
/// between middleware, hooks, and handlers.
///
/// `Extension<T>` retrieves a previously inserted value of type `T`.
/// The value is cloned during extraction, so `T` must implement [`Clone`].
/// Modifying the extracted value does not modify the value stored in the
/// request extensions.
///
/// `Extension<T>` implements [`Deref`] and [`DerefMut`], allowing direct
/// access to the wrapped value.
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, extract::Extension};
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
///
/// A value must be inserted into the request extensions before the handler
/// runs. For example, middleware can insert request-specific data that
/// a handler subsequently extracts.
///
/// # Errors
///
/// Extraction fails if no value of type `T` is present in the request
/// extensions. The failure is returned as [`UnirouteError::Internal`], since the
/// client cannot do anything about it.
pub struct Extension<T>(
    /// The cloned value retrieved from the request extensions.
    pub T,
);

impl<T> Extension<T> {
    /// Consumes the wrapper and returns the owned extension value.
    ///
    /// The value was cloned from the request extensions during extraction;
    /// returning it does not remove or modify the stored extension.
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Provides shared access to the extracted extension value.
impl<T> Deref for Extension<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Provides mutable access to the extracted extension value.
impl<T> DerefMut for Extension<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// -------------------- Extract --------------------

/// Retrieves and clones a value from the request extensions.
impl<T> Extract for Extension<T>
where
    T: Clone + Send + 'static,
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
                    UnirouteError::Internal(Box::new(std::io::Error::other(
                        "Request extension not found",
                    )))
                }),
        )
    }
}
