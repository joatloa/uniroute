use std::{
    future::{Ready, ready},
    ops::Deref,
    sync::Arc,
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

/// An extractor for application data registered on the [`Router`](crate::Router).
///
/// Application data is shared between requests using [`Arc`]. Extracting `AppData<T>`
/// clones the `Arc`, allowing handlers to access the data without cloning the
/// underlying value.
///
/// `AppData<T>` implements [`Deref`], so the wrapped value can be accessed directly.
///
/// # Example
///
/// ```
/// use uniroute::{AppData, Endpoint, Router};
///
/// struct Config {
///     app_name: String,
/// }
///
/// let router = Router::new()
///     .app_data(Config {
///         app_name: "My Application".into(),
///     });
///
/// let endpoint = Endpoint::path("/")
///     .handler(|config: AppData<Config>| async move {
///         config.app_name.clone()
///     });
/// ```
pub struct AppData<T>(pub Arc<T>);

impl<T> Deref for AppData<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

// ----- Extract

impl<T> Extract for AppData<T>
where
    T: Send + Sync + 'static,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(req.app_data::<T>().map(AppData).ok_or_else(|| {
            UnirouteError::Extractor(Box::new(std::io::Error::other(
                "Application data not found",
            )))
        }))
    }
}
