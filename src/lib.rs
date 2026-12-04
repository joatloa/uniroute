pub mod adapters;
mod endpoint;
mod extensions;
pub mod extract;
mod handler;
mod hooks;
mod response;
mod router;

pub use response::ToResponse;

pub use extensions::Extensions;

pub use endpoint::Endpoint;
pub use router::Router;

// ----

use std::{error::Error, pin::Pin};

use bytes::Bytes;
use http_body::Body;

//

pub(crate) type BoxError = Box<dyn Error + Send + Sync>;

pub(crate) type BoxBody = Pin<Box<dyn http_body::Body<Data = Bytes, Error = BoxError>>>;

pub(crate) type HandlerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<http::Response<BoxBody>, BoxError>> + 'a>>;

//

pub type Payload = Pin<Box<dyn Body<Data = Bytes, Error = BoxError>>>;

pub type Request = http::Request<Payload>;

pub enum EitherBody<L, R> {
    Left(L),
    Right(R),
}
