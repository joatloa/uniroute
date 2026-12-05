// ----- Adapters

pub mod adapters;

// ----- Extractors

pub mod extract;
pub use extract::{AppData, Extension, JsonBody, PathParams, QueryParams};

// ----- Handlers

pub mod handler;
pub use handler::Handler;

// ----- Requests

pub mod request;
pub use request::HttpRequest;

// ----- Responses

pub mod response;
pub use response::{
    Cookie, CookieDuration, HttpResponse, HttpResponseBuilder, SameSite, ToResponse,
};

// ----- Endpoints

pub mod endpoint;
pub use endpoint::{Endpoint, EndpointOptions};

// ----- Router

pub mod router;
pub use router::{RouteError, Router};

// ----- Types

pub mod types;
pub use types::{
    EitherBody,
    Extensions,
    OnRequest,
    Payload,
    // Keep BoxBody crate-private.
};

// ----- Errors

pub mod error;
pub use error::{BoxError, Result, UnirouteError};

// ----- Openapi

pub(crate) mod openapi;
