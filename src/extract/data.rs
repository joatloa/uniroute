use std::{
    future::{Ready, ready},
    ops::Deref,
    sync::Arc,
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

// -------------------- Application Data --------------------

/// Extracts application data registered on a [`Router`](crate::Router).
///
/// Application data is registered using
/// [`Router::app_data`](crate::Router::app_data) and stored behind an [`Arc`]. This allows the same value to be shared across
/// requests without copying the underlying application data.
///
/// `Data<T>` wraps an `Arc<T>` and implements [`Deref`], providing direct
/// access to the stored value. Cloning `Data<T>` clones the `Arc`, not the
/// underlying `T`.
///
/// The requested type must match the type registered with
/// [`Router::app_data`](crate::Router::app_data).
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, Router, extract::Data};
///
/// let router = Router::new()
///     .app_data("shared configuration".to_string());
///
/// let endpoint = Endpoint::path("/")
///     .handler(|config: Data<String>| async move {
///         config.to_string()
///     });
/// ```
///
/// # Errors
///
/// Extraction fails if application data of type `T` has not been registered
/// on the router. The failure is returned as
/// [`UnirouteError::Internal`], since the client cannot do anything about it.
///
/// # Thread safety
///
/// `T` must implement `Send + Sync + 'static`. These bounds allow the
/// application data to be shared safely across requests and threads.
#[derive(Clone)]
pub struct Data<T>(
    /// The shared pointer to the registered application data.
    pub Arc<T>,
);

impl<T> Data<T> {
    /// Consumes the wrapper and returns its `Arc<T>`.
    ///
    /// This transfers the shared pointer; it does not clone or unwrap the
    /// underlying application-data value.
    pub fn into_inner(self) -> Arc<T> {
        self.0
    }
}

/// Provides shared access to the application data.
impl<T> Deref for Data<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

// ----- Extract

/// Retrieves the registered application data from the request.
impl<T> Extract for Data<T>
where
    T: Send + Sync + 'static,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let data = req.app_data_arc::<T>().map(Self).ok_or_else(|| {
            UnirouteError::Internal(Box::new(std::io::Error::other(
                "Application data not found",
            )))
        });

        ready(data)
    }
}
