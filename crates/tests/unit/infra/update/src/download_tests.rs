use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest as _, Sha256};
use systemprompt_update::progress::forward_to;
use systemprompt_update::{
    BearerAuth, Cancel, DownloadProgress, InstallStrategy, Product, ReleaseManifest, UpdateError,
    UpdateTarget, Watch, download_verified,
};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const BODY: &[u8] = b"an artifact that stands in for a harness installer";

fn digest_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn manifest(sha256: String, size: u64) -> ReleaseManifest {
    ReleaseManifest {
        version: "2.0.0".to_owned(),
        sha256,
        size,
        notes_url: None,
        notes: None,
        rollout: None,
    }
}

fn target(server: &MockServer, dir: &Path) -> UpdateTarget {
    UpdateTarget {
        product: Product::Harness,
        version: "1.0.0".to_owned(),
        platform: "linux-x86_64".to_owned(),
        base_url: server.uri(),
        channel: Some(systemprompt_update::Channel::try_new("beta").expect("channel")),
        data_dir: dir.to_path_buf(),
        binary_name: "systemprompt-harness".to_owned(),
        install: InstallStrategy::Tarball,
    }
}

async fn serve(server: &MockServer, body: &[u8]) {
    Mock::given(method("GET"))
        .and(path("/v1/harness/download/linux-x86_64"))
        .and(query_param("channel", "beta"))
        .and(header("authorization", "Bearer session-token"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body.to_vec()))
        .mount(server)
        .await;
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.map(|e| e.expect("entry").path()).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn a_verified_download_is_staged_under_the_target_artifact_path() {
    let server = MockServer::start().await;
    serve(&server, BODY).await;
    let dir = tempfile::TempDir::new().expect("dir");
    let target = target(&server, dir.path());
    let calls = AtomicU64::new(0);

    let staged = download_verified(
        &reqwest::Client::new(),
        &target,
        &BearerAuth::new("session-token"),
        &manifest(digest_of(BODY), BODY.len() as u64),
        Watch {
            cancel: &Cancel::new(),
            on_progress: &|p: DownloadProgress| {
                calls.fetch_add(1, Ordering::SeqCst);
                assert_eq!(p.total, BODY.len() as u64);
            },
        },
    )
    .await
    .expect("verified download");

    assert_eq!(staged, target.artifact_path("2.0.0"));
    assert_eq!(std::fs::read(&staged).expect("read"), BODY);
    assert!(calls.load(Ordering::SeqCst) > 0);
    assert_eq!(files_in(dir.path()), vec![staged]);
}

#[tokio::test]
async fn a_cancel_during_the_download_leaves_no_file_behind() {
    let server = MockServer::start().await;
    serve(&server, BODY).await;
    let dir = tempfile::TempDir::new().expect("dir");
    let target = target(&server, dir.path());
    let cancel = Cancel::new();
    let on_progress = {
        let cancel = cancel.clone();
        move |_: DownloadProgress| cancel.cancel()
    };

    let err = download_verified(
        &reqwest::Client::new(),
        &target,
        &BearerAuth::new("session-token"),
        &manifest(digest_of(BODY), BODY.len() as u64),
        Watch {
            cancel: &cancel,
            on_progress: &on_progress,
        },
    )
    .await
    .expect_err("a cancelled download is not accepted");

    assert!(matches!(err, UpdateError::Cancelled), "{err:?}");
    assert!(cancel.is_cancelled());
    assert!(
        files_in(dir.path()).is_empty(),
        "{:?}",
        files_in(dir.path())
    );
}

#[tokio::test]
async fn a_cancel_before_the_download_refuses_it() {
    let server = MockServer::start().await;
    serve(&server, BODY).await;
    let dir = tempfile::TempDir::new().expect("dir");
    let cancel = Cancel::new();
    cancel.cancel();

    let err = download_verified(
        &reqwest::Client::new(),
        &target(&server, dir.path()),
        &BearerAuth::new("session-token"),
        &manifest(digest_of(BODY), BODY.len() as u64),
        Watch {
            cancel: &cancel,
            on_progress: &|_| {},
        },
    )
    .await
    .expect_err("cancelled");
    assert!(matches!(err, UpdateError::Cancelled), "{err:?}");
    assert!(files_in(dir.path()).is_empty());
}

#[tokio::test]
async fn a_digest_mismatch_is_refused_and_the_download_removed() {
    let server = MockServer::start().await;
    serve(&server, BODY).await;
    let dir = tempfile::TempDir::new().expect("dir");
    let expected = digest_of(b"a different artifact");

    let err = download_verified(
        &reqwest::Client::new(),
        &target(&server, dir.path()),
        &BearerAuth::new("session-token"),
        &manifest(expected.clone(), BODY.len() as u64),
        Watch {
            cancel: &Cancel::new(),
            on_progress: &|_| {},
        },
    )
    .await
    .expect_err("mismatched digest");

    match err {
        UpdateError::ChecksumMismatch {
            expected: named,
            actual,
        } => {
            assert_eq!(named, expected);
            assert_eq!(actual, digest_of(BODY));
        },
        other => panic!("expected a checksum mismatch, got {other:?}"),
    }
    assert!(
        files_in(dir.path()).is_empty(),
        "{:?}",
        files_in(dir.path())
    );
}

#[tokio::test]
async fn a_body_longer_than_the_manifest_size_is_refused() {
    let server = MockServer::start().await;
    serve(&server, BODY).await;
    let dir = tempfile::TempDir::new().expect("dir");

    let err = download_verified(
        &reqwest::Client::new(),
        &target(&server, dir.path()),
        &BearerAuth::new("session-token"),
        &manifest(digest_of(BODY), 4),
        Watch {
            cancel: &Cancel::new(),
            on_progress: &|_| {},
        },
    )
    .await
    .expect_err("oversized body");
    assert!(
        matches!(err, UpdateError::SizeMismatch { expected: 4, .. }),
        "{err:?}"
    );
    assert!(files_in(dir.path()).is_empty());
}

#[tokio::test]
async fn a_refused_download_reports_the_status() {
    let server = MockServer::start().await;
    let dir = tempfile::TempDir::new().expect("dir");

    let err = download_verified(
        &reqwest::Client::new(),
        &target(&server, dir.path()),
        &BearerAuth::new("session-token"),
        &manifest(digest_of(BODY), BODY.len() as u64),
        Watch {
            cancel: &Cancel::new(),
            on_progress: &|_| {},
        },
    )
    .await
    .expect_err("nothing is mounted");
    assert!(
        matches!(err, UpdateError::DownloadStatus { status } if status == reqwest::StatusCode::NOT_FOUND),
        "{err:?}"
    );
}

#[tokio::test]
async fn progress_forwarded_to_a_channel_ends_at_the_full_body() {
    let server = MockServer::start().await;
    serve(&server, BODY).await;
    let dir = tempfile::TempDir::new().expect("dir");
    let (tx, rx) = tokio::sync::watch::channel(DownloadProgress::default());

    download_verified(
        &reqwest::Client::new(),
        &target(&server, dir.path()),
        &BearerAuth::new("session-token"),
        &manifest(digest_of(BODY), BODY.len() as u64),
        Watch {
            cancel: &Cancel::new(),
            on_progress: &forward_to(tx),
        },
    )
    .await
    .expect("download");

    let last = *rx.borrow();
    assert_eq!(last.received, BODY.len() as u64);
    assert_eq!(last.percent(), 100);
}
