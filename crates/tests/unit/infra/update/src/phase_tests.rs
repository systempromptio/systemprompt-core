use systemprompt_update::{DownloadProgress, ReleaseManifest, UpdatePhase, UpdateStatus};

fn manifest(notes: Option<&str>) -> ReleaseManifest {
    ReleaseManifest {
        version: "2.0.0".to_owned(),
        sha256: "0".repeat(64),
        size: 100,
        notes_url: None,
        notes: notes.map(str::to_owned),
        rollout: None,
    }
}

#[test]
fn an_available_release_carries_its_notes_into_the_phase() {
    let status = UpdateStatus::Available {
        version: "2.0.0".to_owned(),
        notes_url: None,
    };
    let phase = UpdatePhase::checked(&status, &manifest(Some("- Faster sync")));
    assert_eq!(
        phase,
        UpdatePhase::Available {
            version: "2.0.0".to_owned(),
            notes_url: None,
            notes: Some("- Faster sync".to_owned()),
        }
    );
    assert!(phase.can_install());
}

#[test]
fn current_and_staged_map_to_up_to_date_and_ready() {
    let current = UpdateStatus::Current {
        version: "1.0.0".to_owned(),
    };
    assert_eq!(
        UpdatePhase::checked(&current, &manifest(None)),
        UpdatePhase::UpToDate {
            version: "1.0.0".to_owned()
        }
    );
    let staged = UpdateStatus::Staged {
        version: "2.0.0".to_owned(),
    };
    let ready = UpdatePhase::checked(&staged, &manifest(None));
    assert!(ready.can_restart());
}

#[test]
fn a_check_never_interrupts_a_download_an_install_or_a_disabled_updater() {
    let checked = UpdatePhase::UpToDate {
        version: "1.0.0".to_owned(),
    };
    for busy in [
        UpdatePhase::downloading(
            "2.0.0",
            DownloadProgress {
                received: 10,
                total: 100,
            },
        ),
        UpdatePhase::Installing {
            version: "2.0.0".to_owned(),
        },
        UpdatePhase::Disabled,
    ] {
        assert_eq!(busy.after_check(checked.clone()), busy);
        assert!(!busy.can_check());
    }
    assert_eq!(UpdatePhase::Checking.after_check(checked.clone()), checked);
}

#[test]
fn a_failed_check_keeps_a_ready_release() {
    let ready = UpdatePhase::Ready {
        version: "2.0.0".to_owned(),
    };
    let failed = UpdatePhase::Failed {
        message: "offline".to_owned(),
    };
    assert_eq!(ready.after_check(failed), ready);
}

#[test]
fn a_download_reports_its_percent() {
    let phase = UpdatePhase::downloading(
        "2.0.0",
        DownloadProgress {
            received: 25,
            total: 100,
        },
    );
    assert_eq!(phase.percent(), Some(25));
    assert!(phase.in_progress());
    assert_eq!(phase.version(), Some("2.0.0"));
    assert_eq!(UpdatePhase::Checking.percent(), None);
}

#[test]
fn phases_serialise_with_a_kebab_case_tag() {
    let json = serde_json::to_value(UpdatePhase::UpToDate {
        version: "1.0.0".to_owned(),
    })
    .expect("serialise");
    assert_eq!(json["phase"], "up-to-date");
    let disabled = serde_json::to_value(UpdatePhase::Disabled).expect("serialise");
    assert_eq!(disabled["phase"], "disabled");
}
