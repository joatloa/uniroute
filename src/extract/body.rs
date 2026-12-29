use std::{
    future::Future,
    ops::{Deref, DerefMut},
    pin::Pin,
};

use bytes::Bytes;

use super::Extract;
use crate::{error::UnirouteError, request::HttpRequest, types::Payload};

// -------------------- Json --------------------

/// An extractor that reads and deserializes a JSON request body.
///
/// `Json<T>` consumes the request payload and deserializes its contents into
/// `T` using [`serde_json`]. The target type must implement
/// [`serde::de::DeserializeOwned`] so that the extracted value does not
/// borrow from the request body.
///
/// The request payload is consumed during extraction. The extractor replaces
/// it with an empty payload before reading the original body. Because handler
/// extractors share one mutable payload, use at most one body-consuming
/// extractor (such as `Json<T>`) in a handler.
///
/// `Json<T>` implements [`Deref`] and [`DerefMut`], allowing the extracted
/// value to be accessed and modified directly through the wrapper.
///
/// # Example
///
/// ```
/// use serde::Deserialize;
/// use uniroute::{Endpoint, extract::Json};
///
/// #[derive(Deserialize)]
/// struct CreateUser {
///     username: String,
/// }
///
/// let endpoint = Endpoint::path("/users")
///     .handler(|body: Json<CreateUser>| async move {
///         format!("Creating user: {}", body.username)
///     });
/// ```
///
/// # Errors
///
/// Extraction returns an error if:
///
/// - Reading the request body fails.
/// - The request body contains invalid JSON.
/// - The JSON value cannot be deserialized into `T`.
///
/// Body-reading errors are propagated through [`UnirouteError`]. JSON
/// deserialization errors are wrapped in [`UnirouteError::Extractor`].
pub struct Json<T>(
    /// The owned value deserialized from the request body.
    pub T,
);

impl<T> Json<T> {
    /// Consumes the wrapper and returns the owned value deserialized from JSON.
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Provides shared access to the deserialized JSON value.
impl<T> Deref for Json<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Provides mutable access to the deserialized JSON value.
impl<T> DerefMut for Json<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// -------------------- Extract --------------------

/// Reads the request body and deserializes it into `Json<T>`.
impl<T> Extract for Json<T>
where
    T: serde::de::DeserializeOwned + Send + 'static,
{
    type Error = UnirouteError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>> + Send>>;

    fn extract(_: &HttpRequest, payload: &mut Payload) -> Self::Future {
        use http_body_util::BodyExt;

        let empty = http_body_util::Empty::<Bytes>::new().map_err(|never| match never {});

        let payload = std::mem::replace(payload, Box::pin(empty));

        Box::pin(async move {
            let body = payload.collect().await?.to_bytes();

            let value = serde_json::from_slice(&body)
                .map_err(|err| UnirouteError::Extractor(Box::new(err)))?;

            Ok(Json(value))
        })
    }
}
