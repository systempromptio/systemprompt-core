//! The fetch-verify-compose-reconcile pipeline behind
//! [`ServicesRefreshAuthority::refresh`](super::ServicesRefreshAuthority::refresh).
//!
//! It re-resolves the configured sources, recomposes the tree and — when the
//! composition changed — projects the new composition into the authz tables
//! and refreshes the skill inventory, all in-process. It then advances the
//! `services` epoch, and the services watch re-reads the tree through the
//! `current` link the recompose just swapped. A restart is scheduled only for
//! the one thing a running process cannot re-read, the static services config
//! behind governance hooks, and only when the caller asked for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_identifiers::UserId;
use systemprompt_loader::bundle::bootstrap::baked::BASE_SOURCE_NAME;
use systemprompt_loader::bundle::{BundleCache, BundleError, SourceRefusal, cache_root};
use systemprompt_loader::{BootContext, ConfigLoader, ServicesSourceBootstrap};
use systemprompt_manifest::profile::Profile;
use systemprompt_manifest::services::bundle::ServicesBundleState;
use systemprompt_traits::CacheDomain;

use super::views::{composed_hash_of, provenance_view, source_views};
use super::{
    RestartOnChange, ServicesRefreshAuthority, ServicesRefreshError, ServicesRefreshResponse,
};
use crate::services_reconcile::{ReconcileOutcome, reconcile_fetched_services};

const RESTART_DELAY: Duration = Duration::from_millis(250);
const RESTART_REASON: &str = "admin services refresh";

pub(super) async fn run(
    authority: &ServicesRefreshAuthority,
    actor: &UserId,
    restart: RestartOnChange,
) -> Result<ServicesRefreshResponse, ServicesRefreshError> {
    let boot = &authority.boot;
    let profile = boot.profile();
    let secrets = boot.secrets().get();

    // Why: the boot-time root is fixed for the process; after an in-place import
    // the cache state names the composition actually being served, so "changed"
    // is measured against that and a repeat import is a no-op.
    let cache = BundleCache::new(cache_root(profile));
    let previous = cache.read_state();
    let served_hash = served_hash(&previous.composed_hash, boot);

    let resolved = ServicesSourceBootstrap::resolve(
        profile,
        |name| secrets.get(name).cloned(),
        env!("CARGO_PKG_VERSION"),
    )
    .await
    .map_err(ServicesRefreshError::Resolve)?;

    let new_hash = composed_hash_of(&resolved).map(str::to_owned);
    let changed = new_hash != served_hash;
    // Why: a composition that was swapped in but never projected (a failed
    // earlier reconcile) is finished by the next import even though nothing
    // else changed.
    let unreconciled = new_hash.is_some() && previous.last_reconciled_hash != new_hash;
    let mut reconciled = false;
    if changed || unreconciled {
        // Why: the boot-time root still names the previous tree; the
        // recomposed tree is the one whose config is projected.
        let services = ConfigLoader::load_from_path(
            &resolved.path.join("config").join("config.yaml"),
            Some(profile),
        )
        .map_err(ServicesRefreshError::RecomposedConfig)?;
        let outcome =
            reconcile_fetched_services(profile, &resolved, &services, &authority.database)
                .await
                .map_err(|e| ServicesRefreshError::Reconcile(Box::new(e)))?;
        reconciled = outcome == ReconcileOutcome::Projected;
        authority.epochs.advance(CacheDomain::Services);

        refresh_inventory(authority, actor).await;
    }

    let state = cache.read_state();
    let refused = refused_sources(profile, &cache).map_err(ServicesRefreshError::Refusals)?;
    let restart_recommended = changed && owns_static_config(&cache, &state);
    let restarting = changed && restart == RestartOnChange::Requested;

    tracing::info!(
        user_id = %actor,
        changed,
        reconciled,
        restart_recommended,
        refused = refused.len(),
        composed_hash = new_hash.as_deref().unwrap_or("none"),
        provenance = %provenance_view(&resolved.provenance).kind,
        restarting,
        "Admin services refresh"
    );

    if restarting {
        let shutdown = authority.shutdown.clone();
        authority
            .tasks
            .spawn_cancellable("services_refresh_restart", |cancel| async move {
                tokio::select! {
                    () = cancel.cancelled() => {},
                    () = tokio::time::sleep(RESTART_DELAY) => shutdown.request(RESTART_REASON),
                }
            });
    }

    Ok(ServicesRefreshResponse {
        changed,
        composed_hash: new_hash,
        provenance: provenance_view(&resolved.provenance),
        sources: source_views(&state),
        refused,
        reconciled,
        restart_recommended,
        restarting,
    })
}

async fn refresh_inventory(authority: &ServicesRefreshAuthority, actor: &UserId) {
    match &authority.inventory {
        Some(publisher) => {
            if let Err(error) = publisher.publish_latest(actor).await {
                tracing::warn!(%error, "Inventory refresh after services import failed; the scheduled pass will retry");
            }
        },
        None => {
            tracing::warn!("Inventory publisher is not provided; the inventory was not refreshed");
        },
    }
}

fn served_hash(cached: &str, boot: &BootContext) -> Option<String> {
    (!cached.is_empty()).then(|| cached.to_owned()).or_else(|| {
        boot.services_root()
            .and_then(composed_hash_of)
            .map(str::to_owned)
    })
}

fn refused_sources(
    profile: &Profile,
    cache: &BundleCache,
) -> Result<Vec<SourceRefusal>, BundleError> {
    if profile.services.sources.is_empty() {
        return Ok(Vec::new());
    }
    cache.read_refusals()
}

// Why: governance hooks are read once at boot into the static services config;
// a bundle that ships hooks is the one case an in-process import cannot fully
// serve, so the caller is told a restart would complete it. A manifest that
// cannot be read may own hooks, so it recommends the restart too.
fn owns_static_config(cache: &BundleCache, state: &ServicesBundleState) -> bool {
    state
        .sources
        .iter()
        .filter(|(name, _)| name.as_str() != BASE_SOURCE_NAME)
        .any(|(name, fetched)| match cache.read_manifest(name, &fetched.content_hash) {
            Ok(signed) => !signed.manifest.owns.hooks.is_empty(),
            Err(error) => {
                tracing::warn!(source = %name, %error, "Cached bundle manifest unreadable; recommending a restart");
                true
            },
        })
}
