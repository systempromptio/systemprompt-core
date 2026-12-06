//! The serialised shapes the services-bundle operation answers with, and the
//! projections that build them from the bundle cache and the active root.
//!
//! The root a process booted on is fixed for its lifetime, but an in-place
//! import can fall back, or recover, after boot. The bundle cache records
//! both, so the provenance a status reports is the cache's when it disagrees
//! with the boot root.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContentHash;
use systemprompt_loader::BootContext;
use systemprompt_loader::bundle::{BundleCache, DegradedRecord, SourceRefusal, cache_root};
use systemprompt_manifest::services::bundle::ServicesBundleState;
use systemprompt_manifest::services::root::{ActiveServicesRoot, ServicesProvenance};

use super::ServicesRefreshError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceView {
    pub name: String,
    pub digest: String,
    pub version: String,
    pub content_hash: ContentHash,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceView {
    pub kind: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub composed_hash: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServicesStatusResponse {
    pub active_root: String,
    pub provenance: ProvenanceView,
    pub sources: Vec<SourceView>,

    #[serde(default)]
    pub refused: Vec<SourceRefusal>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_reconciled_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServicesRefreshResponse {
    pub changed: bool,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub composed_hash: Option<String>,

    pub provenance: ProvenanceView,
    pub sources: Vec<SourceView>,

    #[serde(default)]
    pub refused: Vec<SourceRefusal>,

    pub reconciled: bool,
    pub restart_recommended: bool,
    pub restarting: bool,
}

pub(super) fn status(boot: &BootContext) -> Result<ServicesStatusResponse, ServicesRefreshError> {
    let profile = boot.profile();
    let cache = BundleCache::new(cache_root(profile));
    let state = cache.read_state();
    let has_sources = !profile.services.sources.is_empty();

    let mut body = build_status(
        boot.services_root(),
        &profile.paths.services,
        has_sources,
        &state,
    );
    if has_sources {
        body.provenance =
            served_provenance(body.provenance, cache.read_degraded().as_ref(), &state);
        body.refused = cache
            .read_refusals()
            .map_err(ServicesRefreshError::Refusals)?;
    }
    Ok(body)
}

#[must_use]
pub fn source_views(state: &ServicesBundleState) -> Vec<SourceView> {
    state
        .sources
        .iter()
        .map(|(name, s)| SourceView {
            name: name.clone(),
            digest: s.digest.clone(),
            version: s.version.clone(),
            content_hash: s.content_hash.clone(),
            fetched_at: s.fetched_at,
        })
        .collect()
}

#[must_use]
pub fn provenance_view(provenance: &ServicesProvenance) -> ProvenanceView {
    match provenance {
        ServicesProvenance::Bundled => ProvenanceView {
            kind: "bundled".to_owned(),
            composed_hash: None,
            error: None,
        },
        ServicesProvenance::Fetched { composed_hash, .. } => ProvenanceView {
            kind: "fetched".to_owned(),
            composed_hash: Some(composed_hash.clone()),
            error: None,
        },
        ServicesProvenance::LastGood {
            composed_hash,
            error,
        } => ProvenanceView {
            kind: "last_good".to_owned(),
            composed_hash: Some(composed_hash.clone()),
            error: Some(error.clone()),
        },
        ServicesProvenance::BundledFallback { error } => ProvenanceView {
            kind: "bundled".to_owned(),
            composed_hash: None,
            error: Some(error.clone()),
        },
    }
}

#[must_use]
pub const fn composed_hash_of(active: &ActiveServicesRoot) -> Option<&str> {
    match &active.provenance {
        ServicesProvenance::Fetched { composed_hash, .. }
        | ServicesProvenance::LastGood { composed_hash, .. } => Some(composed_hash.as_str()),
        ServicesProvenance::Bundled | ServicesProvenance::BundledFallback { .. } => None,
    }
}

#[must_use]
pub fn served_provenance(
    boot: ProvenanceView,
    degraded: Option<&DegradedRecord>,
    state: &ServicesBundleState,
) -> ProvenanceView {
    let composed_hash = (!state.composed_hash.is_empty()).then(|| state.composed_hash.clone());
    match degraded {
        Some(record) => ProvenanceView {
            kind: record.serving.clone(),
            composed_hash: composed_hash.filter(|_| record.serving == "last_good"),
            error: Some(record.error.clone()),
        },
        None if boot.error.is_some() && composed_hash.is_some() => ProvenanceView {
            kind: "fetched".to_owned(),
            composed_hash,
            error: None,
        },
        None => boot,
    }
}

#[must_use]
pub fn build_status(
    active: Option<&ActiveServicesRoot>,
    fallback_root: &str,
    has_sources: bool,
    state: &ServicesBundleState,
) -> ServicesStatusResponse {
    let active_root = active.map_or_else(
        || fallback_root.to_owned(),
        |root| root.path.display().to_string(),
    );

    let provenance = active.map_or_else(
        || ProvenanceView {
            kind: "bundled".to_owned(),
            composed_hash: None,
            error: None,
        },
        |root| provenance_view(&root.provenance),
    );

    ServicesStatusResponse {
        active_root,
        provenance,
        sources: if has_sources {
            source_views(state)
        } else {
            Vec::new()
        },
        refused: Vec::new(),
        last_reconciled_hash: state.last_reconciled_hash.clone(),
    }
}
