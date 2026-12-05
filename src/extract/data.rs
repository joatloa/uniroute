use std::{
    future::{Ready, ready},
    ops::Deref,
    rc::Rc,
    sync::Arc,
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

// -------------------- Shared Data --------------------

/// An extractor for application data shared across all workers.
///
/// Shared application data is reference-counted using `Arc`.
///
/// # Example
///
/// ```
/// use uniroute::{Endpoint, Router, extract::SharedData};
///
/// let router = Router::new()
///     .app_data("shared configuration".to_string());
///
/// let endpoint = Endpoint::path("/")
///     .handler(|config: SharedData<String>| async move {
///         config.to_string()
///     });
/// ```
pub struct SharedData<T>(pub Arc<T>);

impl<T> Deref for SharedData<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl<T> Extract for SharedData<T>
where
    T: Send + Sync + 'static,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(req.shared_data::<T>().map(Self).ok_or_else(|| {
            UnirouteError::Extractor(Box::new(std::io::Error::other(
                "Shared application data not found",
            )))
        }))
    }
}

// -------------------- Worker Data --------------------

/// An extractor for application data created separately for each worker.
///
/// Worker-local application data is reference-counted using `Rc`.
///
/// # Example
///
/// ```
/// use std::cell::RefCell;
/// use uniroute::{Endpoint, Router, extract::WorkerData};
///
/// let router = Router::new()
///     .app_data_factory(|| RefCell::new(0_usize));
///
/// let endpoint = Endpoint::path("/")
///     .handler(|counter: WorkerData<RefCell<usize>>| async move {
///         *counter.borrow_mut() += 1;
///         counter.borrow().to_string()
///     });
/// ```
pub struct WorkerData<T>(pub Rc<T>);

impl<T> Deref for WorkerData<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl<T> Extract for WorkerData<T>
where
    T: 'static,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(req.local_data::<T>().map(Self).ok_or_else(|| {
            UnirouteError::Extractor(Box::new(std::io::Error::other(
                "Local application data not found",
            )))
        }))
    }
}
