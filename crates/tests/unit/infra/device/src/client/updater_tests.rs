use std::path::Path;

use serde_json::json;
use systemprompt_device::updater::{
    DesktopUpdate, UpdateError, check_digest, desktop_asset, native_installer, nsis_script,
    staged_name,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::gateway::ReleaseManifest;
use systemprompt_models::devices::DevicePlatform;

use crate::client::support::{FakeInstance, FakeResponse};

const BODY: &str = "installer bytes";
const BODY_SHA256: &str = "4b6c2fbd0ad3bc4bc2b2ea0dfef0d9b2b5cb1b4fd3bd2f1bc0da3e95b3d79e83";

fn offer(sha256: &str, size: u64) -> DesktopUpdate {
    DesktopUpdate {
        platform: DevicePlatform::Windows,
        asset: "app-windows",
        manifest: ReleaseManifest {
            version: "0.88.0".to_owned(),
            sha256: sha256.to_owned(),
            size,
            notes_url: None,
        },
    }
}

fn digest_of(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn only_desktop_platforms_have_an_app_asset() {
    assert_eq!(
        desktop_asset(DevicePlatform::Windows).unwrap(),
        "app-windows"
    );
    assert_eq!(desktop_asset(DevicePlatform::Macos).unwrap(), "app-macos");
    assert_eq!(desktop_asset(DevicePlatform::Linux).unwrap(), "app-linux");
    assert!(matches!(
        desktop_asset(DevicePlatform::Android),
        Err(UpdateError::NoDesktopApp { .. })
    ));
}

#[test]
fn a_digest_other_than_the_offered_one_is_refused() {
    let actual = [0xab_u8; 32];
    let hex = "ab".repeat(32);
    check_digest(&hex.to_uppercase(), &actual).unwrap();
    assert!(matches!(
        check_digest(&"cd".repeat(32), &actual),
        Err(UpdateError::DigestMismatch { .. })
    ));
}

#[test]
fn a_version_that_cannot_name_a_file_is_refused() {
    let mut update = offer(BODY_SHA256, 1);
    assert_eq!(staged_name(&update).unwrap(), "app-windows-0.88.0.exe");
    update.manifest.version = "../../evil".to_owned();
    assert!(matches!(
        staged_name(&update),
        Err(UpdateError::UnsafeVersion { .. })
    ));
}

#[test]
fn the_nsis_hand_off_runs_silently_and_quotes_its_paths() {
    let script = nsis_script(
        Path::new(r"C:\Users\o'neil\setup.exe"),
        Path::new(r"C:\Program Files\App\app.exe"),
    );
    assert!(script.contains(r"-FilePath 'C:\Users\o''neil\setup.exe' -ArgumentList '/S'"));
    assert!(script.contains(r"Start-Process -FilePath 'C:\Program Files\App\app.exe'"));
}

#[test]
fn platforms_without_an_installer_say_so() {
    let staged = systemprompt_device::updater::StagedUpdate {
        platform: DevicePlatform::Linux,
        version: "0.88.0".to_owned(),
        path: "app-linux-0.88.0.tar.gz".into(),
    };
    assert!(matches!(
        native_installer(DevicePlatform::Linux, "app".into()).install(&staged),
        Err(UpdateError::Unsupported {
            platform: DevicePlatform::Linux
        })
    ));
}

#[tokio::test]
async fn an_update_is_read_from_the_feed_and_staged_when_its_digest_matches() {
    let sha = digest_of(BODY.as_bytes());
    let size = u64::try_from(BODY.len()).unwrap();
    let manifest = json!({ "version": "0.88.0", "sha256": sha, "size": size });
    let fake = FakeInstance::start(move |request| match request.path() {
        ApiPaths::BRIDGE_LATEST if request.query() == "platform=app-windows" => {
            FakeResponse::json(200, &manifest)
        },
        "/v1/bridge/download/app-windows" => FakeResponse::text(200, BODY),
        _ => FakeResponse::status(404),
    })
    .await;
    let update = fake
        .client()
        .desktop_release(DevicePlatform::Windows)
        .await
        .unwrap();
    assert_eq!(update.manifest.version, "0.88.0");
    let dir = tempfile::tempdir().unwrap();
    let staged = fake
        .client()
        .stage_update(&update, dir.path())
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&staged.path).unwrap(), BODY);

    let tampered = offer(&"00".repeat(32), size);
    let refused = fake.client().stage_update(&tampered, dir.path()).await;
    assert!(matches!(refused, Err(UpdateError::DigestMismatch { .. })));
    let short = offer(&sha, 3);
    let refused = fake.client().stage_update(&short, dir.path()).await;
    assert!(matches!(
        refused,
        Err(UpdateError::TooLarge { expected: 3 })
    ));
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "a refused download leaves nothing behind");
}
