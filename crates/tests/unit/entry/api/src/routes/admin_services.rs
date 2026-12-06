use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{TimeZone, Utc};
use systemprompt_api::routes::admin::services::held_back_block;
use systemprompt_identifiers::ContentHash;
use systemprompt_loader::bundle::{BundleCache, DegradedRecord, RefusalKind, SourceRefusal};
use systemprompt_manifest::services::bundle::{BundleSourceState, ServicesBundleState};
use systemprompt_manifest::services::root::{ActiveServicesRoot, ServicesProvenance};
use systemprompt_runtime::services_refresh::{
    ProvenanceView, RefreshLock, build_status, served_provenance,
};

fn staged_state() -> ServicesBundleState {
    let mut sources = BTreeMap::new();
    sources.insert(
        "astound".to_owned(),
        BundleSourceState {
            digest: "sha256:aaa".to_owned(),
            version: "1.4.0".to_owned(),
            content_hash: ContentHash::new(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            ),
            fetched_at: Utc
                .with_ymd_and_hms(2026, 9, 10, 8, 0, 0)
                .single()
                .expect("valid timestamp"),
        },
    );
    ServicesBundleState {
        composed_hash: "composed-1".to_owned(),
        last_reconciled_hash: Some("composed-0".to_owned()),
        sources,
    }
}

#[test]
fn no_sources_reports_bundled_with_no_source_rows() {
    let active = ActiveServicesRoot {
        path: PathBuf::from("/app/services"),
        base: PathBuf::from("/app/services"),
        provenance: ServicesProvenance::Bundled,
    };

    let status = build_status(
        Some(&active),
        "/app/services",
        false,
        &ServicesBundleState::default(),
    );

    assert_eq!(status.provenance.kind, "bundled");
    assert_eq!(status.active_root, "/app/services");
    assert!(status.sources.is_empty());
    assert_eq!(status.provenance.composed_hash, None);
    assert_eq!(status.last_reconciled_hash, None);
}

#[test]
fn no_sources_ignores_a_stale_cache_state() {
    let status = build_status(None, "/app/services", false, &staged_state());

    assert_eq!(status.provenance.kind, "bundled");
    assert!(
        status.sources.is_empty(),
        "a profile with no sources must not report cached source rows"
    );
}

#[test]
fn a_fetched_root_reports_its_sources_and_hash() {
    let mut versions = BTreeMap::new();
    versions.insert("astound".to_owned(), "1.4.0".to_owned());
    let active = ActiveServicesRoot {
        path: PathBuf::from("/app/cache/current"),
        base: PathBuf::from("/app/services"),
        provenance: ServicesProvenance::Fetched {
            composed_hash: "composed-1".to_owned(),
            versions,
        },
    };

    let status = build_status(Some(&active), "/app/services", true, &staged_state());

    assert_eq!(status.provenance.kind, "fetched");
    assert_eq!(
        status.provenance.composed_hash.as_deref(),
        Some("composed-1")
    );
    assert_eq!(status.provenance.error, None);
    assert_eq!(status.active_root, "/app/cache/current");
    assert_eq!(status.last_reconciled_hash.as_deref(), Some("composed-0"));
    assert_eq!(status.sources.len(), 1);
    let source = &status.sources[0];
    assert_eq!(source.name, "astound");
    assert_eq!(source.digest, "sha256:aaa");
    assert_eq!(source.version, "1.4.0");
    assert_eq!(
        source.content_hash,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    );
}

#[test]
fn a_last_good_root_carries_the_failure_text() {
    let active = ActiveServicesRoot {
        path: PathBuf::from("/app/cache/current"),
        base: PathBuf::from("/app/services"),
        provenance: ServicesProvenance::LastGood {
            composed_hash: "composed-1".to_owned(),
            error: "source astound: fetch failed: connection refused".to_owned(),
        },
    };

    let status = build_status(Some(&active), "/app/services", true, &staged_state());

    assert_eq!(status.provenance.kind, "last_good");
    assert_eq!(
        status.provenance.error.as_deref(),
        Some("source astound: fetch failed: connection refused")
    );
}

#[test]
fn a_bundled_fallback_reports_bundled_and_keeps_the_error() {
    let active = ActiveServicesRoot {
        path: PathBuf::from("/app/services"),
        base: PathBuf::from("/app/services"),
        provenance: ServicesProvenance::BundledFallback {
            error: "no cached bundle".to_owned(),
        },
    };

    let status = build_status(Some(&active), "/app/services", true, &staged_state());

    assert_eq!(status.provenance.kind, "bundled");
    assert_eq!(status.provenance.error.as_deref(), Some("no cached bundle"));
}

#[test]
fn status_serialises_with_the_documented_field_names() {
    let status = build_status(
        None,
        "/app/services",
        false,
        &ServicesBundleState::default(),
    );
    let json = serde_json::to_value(&status).expect("status serialises");

    assert!(json.get("active_root").is_some());
    assert_eq!(json["provenance"]["kind"], "bundled");
    assert_eq!(json["sources"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn a_second_refresh_cannot_take_the_single_flight_lock() {
    let lock = RefreshLock::default();
    let held = lock.try_acquire().expect("first caller takes the lock");

    assert!(
        lock.try_acquire().is_none(),
        "a concurrent refresh must be refused, not queued"
    );

    drop(held);
    assert!(
        lock.try_acquire().is_some(),
        "the lock must be released when the refresh finishes"
    );
}

fn boot_view(kind: &str, error: Option<&str>) -> ProvenanceView {
    ProvenanceView {
        kind: kind.to_owned(),
        composed_hash: Some("composed-0".to_owned()),
        error: error.map(str::to_owned),
    }
}

#[test]
fn a_fallback_recorded_after_boot_replaces_the_boot_provenance() {
    let record = DegradedRecord {
        serving: "last_good".to_owned(),
        error: "verification failed: bundle requires core >=0.83, this build is 0.82.0".to_owned(),
        recorded_at: "2026-11-20T10:45:00+00:00".to_owned(),
    };

    let served = served_provenance(boot_view("fetched", None), Some(&record), &staged_state());

    assert_eq!(served.kind, "last_good");
    assert_eq!(served.composed_hash.as_deref(), Some("composed-1"));
    assert!(served.error.is_some_and(|e| e.contains("requires core")));
}

#[test]
fn an_import_that_recovered_after_a_boot_fallback_reads_as_fetched() {
    let served = served_provenance(
        boot_view("last_good", Some("registry unreachable")),
        None,
        &staged_state(),
    );

    assert_eq!(served.kind, "fetched");
    assert_eq!(served.composed_hash.as_deref(), Some("composed-1"));
    assert_eq!(served.error, None);
}

#[test]
fn a_healthy_boot_with_no_record_keeps_its_provenance() {
    let boot = boot_view("fetched", None);

    assert_eq!(served_provenance(boot.clone(), None, &staged_state()), boot);
}

fn refused_kit() -> SourceRefusal {
    SourceRefusal {
        source: "kit".to_owned(),
        kind: RefusalKind::RequiresCore,
        reason: "bundle requires core >=0.88".to_owned(),
        attempted_digest: None,
        serving_version: "4.2.0".to_owned(),
        serving_digest: "sha256:aaa".to_owned(),
        recorded_at: Utc
            .with_ymd_and_hms(2026, 11, 24, 8, 0, 0)
            .single()
            .expect("valid timestamp"),
    }
}

#[test]
fn the_probe_block_names_a_held_back_source() {
    let root = tempfile::tempdir().expect("tempdir");
    let cache = BundleCache::new(root.path());
    assert_eq!(held_back_block(true, &cache), None);

    cache.write_refusals(&[refused_kit()]).expect("write");

    let block = held_back_block(true, &cache).expect("held back");
    assert_eq!(block["serving"], "held_back");
    assert_eq!(block["sources"][0]["source"], "kit");
    assert_eq!(
        held_back_block(false, &cache),
        None,
        "a profile with no sources holds nothing back, whatever the cache kept"
    );
}

#[test]
fn the_probe_block_is_degraded_when_the_record_cannot_be_read() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::write(root.path().join("refusals.json"), "{").expect("write");

    let block = held_back_block(true, &BundleCache::new(root.path())).expect("unknown");

    assert_eq!(block["serving"], "unknown");
}
