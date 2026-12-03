use systemprompt_update::{ReleaseManifest, UpdateError, UpdateStatus, compare, is_newer};

fn manifest(version: &str) -> ReleaseManifest {
    ReleaseManifest {
        version: version.to_owned(),
        sha256: "0".repeat(64),
        size: 1,
        notes_url: Some("https://example.test/notes".to_owned()),
        notes: None,
        rollout: None,
    }
}

#[test]
fn a_newer_remote_is_available() {
    assert_eq!(
        compare("1.0.0", None, &manifest("1.1.0")).expect("compare"),
        UpdateStatus::Available {
            version: "1.1.0".to_owned(),
            notes_url: Some("https://example.test/notes".to_owned()),
        }
    );
}

#[test]
fn the_same_or_an_older_remote_is_current() {
    for remote in ["1.0.0", "0.9.9"] {
        assert_eq!(
            compare("1.0.0", None, &manifest(remote)).expect("compare"),
            UpdateStatus::Current {
                version: "1.0.0".to_owned()
            }
        );
    }
}

#[test]
fn versions_compare_by_semver_not_lexically() {
    assert!(is_newer("0.1.10", "0.1.9"));
    assert!(!is_newer("0.1.9", "0.1.10"));
    assert!(!is_newer("not-a-version", "0.1.0"));
}

#[test]
fn a_staged_copy_of_the_remote_is_reported_as_staged() {
    assert_eq!(
        compare("1.0.0", Some("1.1.0"), &manifest("1.1.0")).expect("compare"),
        UpdateStatus::Staged {
            version: "1.1.0".to_owned()
        }
    );
}

#[test]
fn a_staged_release_older_than_the_running_build_is_ignored() {
    assert_eq!(
        compare("1.2.0", Some("1.1.0"), &manifest("1.1.0")).expect("compare"),
        UpdateStatus::Current {
            version: "1.2.0".to_owned()
        }
    );
}

#[test]
fn unparseable_versions_are_errors_not_updates() {
    assert!(matches!(
        compare("1.0.0", None, &manifest("latest")),
        Err(UpdateError::BadRemoteVersion { .. })
    ));
    assert!(matches!(
        compare("dev", None, &manifest("1.0.0")),
        Err(UpdateError::BadLocalVersion { .. })
    ));
}
