/// Cookie types and utilities used by Uniroute.
///
/// These types are re-exported from the [`cookie`] crate.
pub use cookie::{Cookie, SameSite};

/// The duration type used for cookie expiration and maximum-age settings.
///
/// This is an alias for [`cookie::time::Duration`].
pub use cookie::time::Duration as CookieDuration;
