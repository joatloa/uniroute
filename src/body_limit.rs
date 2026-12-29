//! Limits how much of a request body is read.

use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, ready},
};

use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};

use crate::{UnirouteError, error::PayloadTooLarge, types::Payload};

// -------------------- Constants --------------------

/// The limit of routers and endpoints that do not set one: 2 MiB.
pub(crate) const DEFAULT_BODY_LIMIT: usize = 2 * 1024 * 1024;

// -------------------- Body Limit --------------------

/// The limit of one request. It starts as the router's, and becomes the
/// endpoint's once the request is matched.
#[derive(Clone)]
pub(crate) struct BodyLimit(Arc<AtomicUsize>);

impl BodyLimit {
    pub(crate) fn new(limit: usize) -> Self {
        Self(Arc::new(AtomicUsize::new(limit)))
    }

    pub(crate) fn set(&self, limit: usize) {
        self.0.store(limit, Ordering::Relaxed);
    }

    /// Limits a body. `declared` is the request's `Content-Length`, which allows
    /// rejecting it without reading anything.
    pub(crate) fn apply(&self, body: Payload, declared: Option<u64>) -> Payload {
        Box::pin(LimitedBody {
            body,
            limit: self.clone(),
            declared: declared.unwrap_or(0),
            read: 0,
            failed: false,
        })
    }
}

// -------------------- Limited Body --------------------

struct LimitedBody {
    body: Payload,
    limit: BodyLimit,
    declared: u64,
    read: u64,
    failed: bool,
}

impl LimitedBody {
    fn too_large(&mut self) -> UnirouteError {
        self.failed = true;
        let limit = self.limit.0.load(Ordering::Relaxed);

        UnirouteError::Extractor(Box::new(PayloadTooLarge::new(limit)))
    }

    fn exceeds(&self, size: u64) -> bool {
        size > self.limit.0.load(Ordering::Relaxed) as u64
    }
}

impl Body for LimitedBody {
    type Data = Bytes;
    type Error = UnirouteError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, UnirouteError>>> {
        let this = self.get_mut();
        if this.failed {
            return Poll::Ready(None);
        }
        if this.exceeds(this.declared) {
            return Poll::Ready(Some(Err(this.too_large())));
        }

        let frame = ready!(this.body.as_mut().poll_frame(cx));
        if let Some(data) = frame
            .as_ref()
            .and_then(|frame| frame.as_ref().ok()?.data_ref())
        {
            this.read += data.len() as u64;
            if this.exceeds(this.read) {
                return Poll::Ready(Some(Err(this.too_large())));
            }
        }

        Poll::Ready(frame)
    }

    fn is_end_stream(&self) -> bool {
        self.failed || (!self.exceeds(self.declared) && self.body.is_end_stream())
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}
