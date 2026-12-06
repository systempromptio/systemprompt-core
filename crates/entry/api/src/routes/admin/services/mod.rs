//! Admin endpoints reporting and refreshing the services bundle composition.
//!
//! `GET /status` answers "what tree is this instance actually serving, and
//! why" — including the failure text when the instance fell back to a cached
//! or baked tree, so an instance running yesterday's bundle does not look
//! healthy — and names every source held back on its previous bundle, since
//! a composition with a refused kit in it otherwise looks like any other.
//! `POST /refresh` re-runs the boot-time resolution against the
//! configured sources, recomposes, and when the composition changed projects
//! it into the authz tables and the inventory in-process; `restart=true` is
//! an opt-in for the static config a running process cannot re-read. Its
//! reply carries the provenance of what it resolved and the sources it held
//! back, so "nothing new" and "refused" are different answers.
//!
//! Both run through the kernel's sealed
//! [`ServicesRefreshAuthority`](systemprompt_runtime::services_refresh::ServicesRefreshAuthority),
//! whose one single-flight lock refuses a second concurrent refresh.
//! [`ServicesRefresh`] is the in-process handle extensions run the same
//! refresh through.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod refresh;
mod status;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use systemprompt_extension::MissingDependency;
use systemprompt_runtime::AppContext;
use systemprompt_runtime::services_refresh::ServicesRefreshAuthority;

pub use refresh::{RefreshQuery, ServicesRefresh, refresh};
pub use status::{held_back_block, status};

pub(super) fn router() -> Router<AppContext> {
    Router::new()
        .route("/status", get(status))
        .route("/refresh", post(refresh))
}

fn authority(ctx: &AppContext) -> Result<&Arc<ServicesRefreshAuthority>, MissingDependency> {
    ctx.kernel().state().get::<Arc<ServicesRefreshAuthority>>()
}
