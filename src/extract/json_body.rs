use std::{
    ops::{Deref, DerefMut},
    pin::Pin,
};

use bytes::Bytes;

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

/// An extractor that deserializes a JSON request body.
///
/// The request body is consumed and deserialized into `T` using
/// [`serde_json`]. The target type must implement
/// [`serde::de::DeserializeOwned`].
///
/// `JsonBody<T>` implements [`Deref`] and [`DerefMut`], allowing direct access
/// to the deserialized value.
///
/// # Example
///
/// ```
/// use serde::Deserialize;
/// use uniroute::{Endpoint, JsonBody};
///
/// #[derive(Deserialize)]
/// struct CreateUser {
///     username: String,
/// }
///
/// let endpoint = Endpoint::path("/users")
///     .handler(|body: JsonBody<CreateUser>| async move {
///         format!("Creating user: {}", body.username)
///     });
/// ```
///
/// # Errors
///
/// Extraction fails if the request body cannot be read or contains invalid
/// JSON. These errors are returned as [`UnirouteError::Extractor`] or the
/// corresponding body error.
pub struct JsonBody<T>(pub T);

impl<T> Deref for JsonBody<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for JsonBody<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// ----- Extract

impl<T> Extract for JsonBody<T>
where
    T: serde::de::DeserializeOwned + 'static,
{
    type Error = UnirouteError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>>>>;

    fn extract(_: &HttpRequest, payload: &mut Payload) -> Self::Future {
        use http_body_util::BodyExt;

        let empty = http_body_util::Empty::<Bytes>::new().map_err(|never| match never {});

        let payload = std::mem::replace(payload, Box::pin(empty));

        Box::pin(async move {
            let body = payload.collect().await?.to_bytes();

            let value = serde_json::from_slice(&body)
                .map_err(|err| UnirouteError::Extractor(Box::new(err)))?;

            Ok(JsonBody(value))
        })
    }
}
