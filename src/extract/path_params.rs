use std::{
    collections::HashMap,
    future::{Ready, ready},
    ops::{Deref, DerefMut},
};

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

pub struct PathParams<T>(pub T);

impl<T> Deref for PathParams<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for PathParams<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// ----- Extract

impl<T> Extract for PathParams<T>
where
    T: serde::de::DeserializeOwned,
{
    type Error = UnirouteError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn extract(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let result = req
            .extensions()
            .get::<HashMap<String, String>>()
            .ok_or_else(|| {
                UnirouteError::Extractor(Box::new(std::io::Error::other(
                    "Path parameters not found",
                )))
            })
            .and_then(|params| {
                let query = serde_urlencoded::to_string(params)
                    .map_err(|err| UnirouteError::Extractor(Box::new(err)))?;

                serde_urlencoded::from_str::<T>(&query)
                    .map(PathParams)
                    .map_err(|err| UnirouteError::Extractor(Box::new(err)))
            });

        ready(result)
    }
}
