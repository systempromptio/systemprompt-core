//! The document store's kernel-facing contracts the API composes without
//! naming the files capability.
//!
//! The live-page, internal-link and bridge Drive routes are member route
//! sets; what stays here is what the kernel itself calls or hands them. A set
//! that selects a [`SubjectRate`](super::SubjectRate) receives the limiter the
//! API mount builds as a [`SubjectChargeHandle`] request extension, layered
//! innermost on each of its routes, so a wrap the member selects cannot
//! pre-insert one its handlers would read; its handlers charge the
//! [`SubjectCharge`] with a key derived from the credential they verified.
//!
//! The `documents` member provides, sealed, the one [`DocumentsKernel`] of
//! the process: the boot step that registers the document folders as
//! access-control entities, and the `endpoints.documents` block of the root
//! discovery document. Kernel code calls it with the kernel's own resolution.
//! Without the member the API runs no folder reconcile and reports the store
//! as disabled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use systemprompt_traits::BoxedSource;

use crate::Resolved;

pub type ClientIpResolver =
    Arc<dyn Fn(&HeaderMap, Option<&ConnectInfo<SocketAddr>>) -> Option<IpAddr> + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum FilesSurfaceError {
    #[error("the files routes need the document store")]
    Unbound,
    #[error("the document folder entities do not reconcile")]
    Reconcile(#[source] BoxedSource),
    #[error("the documents discovery block does not serialise")]
    Discovery(#[source] serde_json::Error),
    #[error("the document search configuration cannot be used")]
    SearchConfig(#[source] BoxedSource),
}

/// A per-subject limiter a handler charges with a key it derives from a
/// credential it verified; a refusal is a [`ChargeRefused`], which answers
/// 429 with `Retry-After`.
pub trait SubjectCharge: Send + Sync + std::fmt::Debug {
    fn charge(&self, key: &str) -> Result<(), ChargeRefused>;
}

/// A refused [`SubjectCharge::charge`]: the wait before the subject may be
/// charged again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeRefused {
    pub retry_after: std::time::Duration,
}

impl IntoResponse for ChargeRefused {
    fn into_response(self) -> Response {
        let wait = self.retry_after;
        let secs = (wait.as_secs() + u64::from(wait.subsec_nanos() > 0)).max(1);
        let mut response = StatusCode::TOO_MANY_REQUESTS.into_response();
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from(secs));
        response
    }
}

pub type DynSubjectCharge = Arc<dyn SubjectCharge>;

/// The per-subject limiter the API mount hands every route of a set that
/// selects a [`SubjectRate`](super::SubjectRate), as a request extension
/// layered innermost on each route.
///
/// It holds no limiter when the node's rate limits are disabled. A route of
/// such a set whose request carries no handle was mounted without the word
/// and refuses the request rather than run unthrottled.
#[derive(Debug, Clone)]
pub struct SubjectChargeHandle(Option<DynSubjectCharge>);

impl SubjectChargeHandle {
    #[must_use]
    pub const fn new(charge: Option<DynSubjectCharge>) -> Self {
        Self(charge)
    }

    #[must_use]
    pub const fn charge(&self) -> Option<&DynSubjectCharge> {
        self.0.as_ref()
    }
}

/// The `documents` member's kernel-facing work: the boot steps and the
/// discovery block.
///
/// The boot steps register the folder entities and check the search's
/// text-search configuration.
///
/// Held as `Arc<dyn DocumentsKernel>` in the kernel state, hence
/// `#[async_trait]`.
#[async_trait::async_trait]
pub trait DocumentsKernel: Send + Sync + std::fmt::Debug {
    async fn reconcile_folder_entities(
        &self,
        kernel: &Resolved<'_>,
    ) -> Result<u64, FilesSurfaceError>;

    async fn verify_search_config(&self, kernel: &Resolved<'_>) -> Result<(), FilesSurfaceError>;

    // JSON: the block is merged verbatim into the discovery document, whose
    // wire shape the documents member owns.
    fn discovery(
        &self,
        kernel: &Resolved<'_>,
        base: &str,
    ) -> Result<serde_json::Value, FilesSurfaceError>;
}

pub type DynDocumentsKernel = Arc<dyn DocumentsKernel>;
