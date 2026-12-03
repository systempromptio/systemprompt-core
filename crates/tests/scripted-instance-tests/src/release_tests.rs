//! The scripted harness release feed driven by the update slice the harness
//! links: the check finds the scripted release with its notes, the download
//! is verified against the advertised size and SHA-256 and lands whole, and a
//! caller holding no credential the instance issued, or an instance with no
//! scripted release, is refused.

use reqwest::StatusCode;
use systemprompt_scripted_instance::{HarnessRelease, Route, ScriptedInstance};
use systemprompt_update::{
    BearerAuth, Cancel, Channel, UpdateError, UpdateTarget, check, download_verified,
};

const ARTIFACT: &[u8] = b"scripted harness build";
const NOTES: &str = "## Fixes\n- faster start";

async fn instance() -> ScriptedInstance {
    ScriptedInstance::builder()
        .harness_release(HarnessRelease {
            version: "0.90.1".to_owned(),
            bytes: ARTIFACT.to_vec(),
            notes: Some(NOTES.to_owned()),
        })
        .start()
        .await
        .unwrap()
}

fn target(instance: &ScriptedInstance, dir: &tempfile::TempDir) -> UpdateTarget {
    UpdateTarget::harness(
        "0.90.0",
        instance.base_url(),
        Some(Channel::try_new("canary").unwrap()),
        dir.path().to_path_buf(),
        "systemprompt-harness",
    )
    .unwrap()
}

#[tokio::test]
async fn a_harness_checks_downloads_and_verifies_the_scripted_release() {
    let instance = instance().await;
    let dir = tempfile::tempdir().unwrap();
    let target = target(&instance, &dir);
    let http = reqwest::Client::new();
    let auth = BearerAuth::new(instance.pat().as_str());

    let (status, manifest) = check(&http, &target, &auth, None, true).await.unwrap();
    assert!(status.is_available(), "{status:?}");
    assert_eq!(manifest.version, "0.90.1");
    assert_eq!(manifest.notes.as_deref(), Some(NOTES));
    assert_eq!(manifest.size, u64::try_from(ARTIFACT.len()).unwrap());

    let artifact = download_verified(
        &http,
        &target,
        &auth,
        &manifest,
        systemprompt_update::Watch {
            cancel: &Cancel::new(),
            on_progress: &|_| {},
        },
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(&artifact).unwrap(), ARTIFACT);

    let releases: Vec<_> = instance
        .requests()
        .into_iter()
        .filter(|r| r.route == Route::Release)
        .collect();
    assert_eq!(releases.len(), 2);
    assert!(
        releases.iter().all(|r| r
            .query
            .as_deref()
            .is_some_and(|q| q.contains("channel=canary"))),
        "{releases:?}"
    );
}

#[tokio::test]
async fn a_caller_without_an_issued_credential_is_refused() {
    let instance = instance().await;
    let dir = tempfile::tempdir().unwrap();
    let target = target(&instance, &dir);

    let refused = check(
        &reqwest::Client::new(),
        &target,
        &BearerAuth::new("not-issued-here"),
        None,
        false,
    )
    .await
    .unwrap_err();

    assert!(
        matches!(refused, UpdateError::FeedStatus { status } if status == StatusCode::UNAUTHORIZED),
        "{refused:?}"
    );
}

#[tokio::test]
async fn an_instance_with_no_scripted_release_answers_not_found() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let target = target(&instance, &dir);

    let missing = check(
        &reqwest::Client::new(),
        &target,
        &BearerAuth::new(instance.pat().as_str()),
        None,
        false,
    )
    .await
    .unwrap_err();

    assert!(
        matches!(missing, UpdateError::FeedStatus { status } if status == StatusCode::NOT_FOUND),
        "{missing:?}"
    );
}
