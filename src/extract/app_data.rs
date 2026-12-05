use std::{
    future::{Ready, ready},
    ops::Deref,
    rc::Rc,
    sync::Arc,
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

/// An extractor for application data registered on the router.
///
/// Application data can either be shared across workers using `Arc` or
/// created separately for each worker using `Rc`.
///
/// Both variants implement `Deref`, so handlers can access the underlying
/// value directly.
///
/// # Example
///
/// ```
/// use std::cell::RefCell;
/// use uniroute::{AppData, Endpoint, Router};
///
/// let router = Router::new()
///     .app_data_factory(|| RefCell::new(0_usize));
///
/// let endpoint = Endpoint::path("/")
///     .handler(|counter: AppData<RefCell<usize>>| async move {
///         *counter.borrow_mut() += 1;
///         counter.borrow().to_string()
///     });
/// ```
pub enum AppData<T> {
    /// Application data shared across workers.
    Shared(Arc<T>),

    /// Application data owned by a single worker.
    Local(Rc<T>),
}

impl<T> Deref for AppData<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Shared(data) => data.as_ref(),
            Self::Local(data) => data.as_ref(),
        }
    }
}

impl<T> Extract for AppData<T>
where
    T: 'static,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(req.app_data::<T>().ok_or_else(|| {
            UnirouteError::Extractor(Box::new(std::io::Error::other(
                "Application data not found",
            )))
        }))
    }
}
