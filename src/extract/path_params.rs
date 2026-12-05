use std::{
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
        let params = req.match_info();

        let result = serde_urlencoded::to_string(params)
            .map_err(|err| UnirouteError::Extractor(Box::new(err)))
            .and_then(|query| {
                serde_urlencoded::from_str::<T>(&query)
                    .map(PathParams)
                    .map_err(|err| UnirouteError::Extractor(Box::new(err)))
            });

        ready(result)
    }
}
