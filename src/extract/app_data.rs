use std::{
    future::{Ready, ready},
    ops::Deref,
    sync::Arc,
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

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
