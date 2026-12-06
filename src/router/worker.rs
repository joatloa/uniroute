use std::{rc::Rc, sync::Arc};

use crate::{
    Extensions, HttpRequest, HttpResponse,
    error::UnirouteError,
    router::{RouterInner, handle_request},
    types::{BoxBody, Payload, SharedAppData},
};

/// A router instance initialized for a single server worker.
///
/// A `WorkerRouter` shares the router configuration through an `Arc` and owns
/// the application-data values created for its worker through an `Rc`.
/// Those local values may be `!Send` and `!Sync`.
///
/// Create one using [`crate::router::Router::worker`].
pub struct WorkerRouter {
    /// Shared, immutable router configuration.
    pub(crate) inner: Arc<RouterInner>,

    /// Application data initialized specifically for this worker.
    pub(crate) app_data: Rc<Extensions>,
}

impl WorkerRouter {
    /// Returns the application data owned by this worker.
    ///
    /// The returned `Rc` points to the same application-data map used by
    /// requests handled through this worker.
    pub(crate) fn app_data(&self) -> Rc<Extensions> {
        Rc::clone(&self.app_data)
    }

    /// Returns the shared application data across workers.
    pub(crate) fn shared_app_data(&self) -> Arc<SharedAppData> {
        Arc::clone(&self.inner.shared_app_data)
    }

    /// Processes an incoming request using this worker's router configuration.
    ///
    /// Router middleware wraps the complete dispatch pipeline, including
    /// route matching and the on-request hook. Errors are passed to the
    /// configured error handler, if one is registered.
    pub async fn handle(
        &self,
        request: HttpRequest,
        payload: Payload,
    ) -> Result<Option<HttpResponse<BoxBody>>, UnirouteError> {
        handle_request(&self.inner, request, payload).await
    }
}
