//! Cookie types and utilities re-exported from the `cookie` crate.
//!
//! Uniroute re-exports the cookie types from the [`cookie`] crate so
//! applications can construct and configure cookies without depending
//! on a separate import path.
//!
//! These types can be used with [`HttpResponseBuilder::cookie`](crate::HttpResponseBuilder::cookie) to add
//! `Set-Cookie` headers to an HTTP response.

/// A cookie that can be added to an HTTP response.
///
/// This is a re-export of [`cookie::Cookie`].
///
/// Use this type to create cookies and configure attributes such as
/// expiration, path, domain, security, and same-site policy.
pub use cookie::Cookie;

/// The same-site policy for a cookie.
///
/// This is a re-export of [`cookie::SameSite`].
///
/// The policy controls whether a cookie is sent with cross-site requests.
pub use cookie::SameSite;

/// A duration used by cookie expiration and maximum-age settings.
///
/// This is an alias for [`cookie::time::Duration`].
pub use cookie::time::Duration as CookieDuration;
