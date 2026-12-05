use std::path::Path;

use systemprompt_agent_runs::remote::{
    SessionDirs, mode_report, resolve_pin_supported, seal_base, vet_repository, write_patch,
};
use systemprompt_agent_runs::{
    RemoteRuntimeConfig, RemoteSessions, RemoteStartError, SessionRuntime,
};
use systemprompt_identifiers::{ContextId, InstanceId};
use systemprompt_models::sessions::{
    ClientSurface, DeviceControl, ExecutionMode, InstanceModePolicy, ModeAvailability,
    ModeUnavailable, RemoteIsolation,
};

fn availability(
    report: &systemprompt_models::sessions::ModeAvailabilityReport,
    mode: ExecutionMode,
) -> ModeAvailability {
    report
        .modes
        .iter()
        .find(|offer| offer.mode == mode)
        .unwrap()
        .availability
}

const UNAVAILABLE: ModeAvailability = ModeAvailability::Unavailable {
    reason: ModeUnavailable::NoSandboxBackend,
};

#[test]
fn a_phone_and_the_web_are_offered_only_remote() {
    for surface in [
        ClientSurface::Phone,
        ClientSurface::Web,
        ClientSurface::Server,
    ] {
        let report = mode_report(
            surface,
            &InstanceModePolicy::every_mode(),
            ModeAvailability::Available,
        );
        assert_eq!(report.surface, surface);
        assert_eq!(report.modes.len(), 3);
        for mode in [ExecutionMode::Unrestricted, ExecutionMode::Sandboxed] {
            assert_eq!(
                availability(&report, mode),
                ModeAvailability::Unavailable {
                    reason: ModeUnavailable::NotOnThisSurface
                }
            );
        }
        assert_eq!(
            availability(&report, ExecutionMode::Remote),
            ModeAvailability::Available
        );
    }
}

#[test]
fn a_desktop_is_offered_every_mode_the_instance_allows() {
    let policy =
        InstanceModePolicy::try_new([ExecutionMode::Sandboxed, ExecutionMode::Remote]).unwrap();
    let report = mode_report(ClientSurface::Desktop, &policy, ModeAvailability::Available);
    assert_eq!(
        availability(&report, ExecutionMode::Unrestricted),
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::DisabledByInstance
        }
    );
    assert_eq!(
        availability(&report, ExecutionMode::Sandboxed),
        ModeAvailability::Available
    );
    assert_eq!(
        availability(&report, ExecutionMode::Remote),
        ModeAvailability::Available
    );
}

#[test]
fn remote_carries_the_nodes_isolation_answer_and_a_disallowed_remote_says_so() {
    let report = mode_report(
        ClientSurface::Phone,
        &InstanceModePolicy::every_mode(),
        UNAVAILABLE,
    );
    assert_eq!(availability(&report, ExecutionMode::Remote), UNAVAILABLE);
    let local_only = InstanceModePolicy::try_new([ExecutionMode::Sandboxed]).unwrap();
    let report = mode_report(
        ClientSurface::Phone,
        &local_only,
        ModeAvailability::Available,
    );
    assert_eq!(
        availability(&report, ExecutionMode::Remote),
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::DisabledByInstance
        }
    );
}

#[test]
fn the_provisional_defaults_are_the_documented_ones() {
    let config = RemoteRuntimeConfig::provisional(Path::new("/data"), InstanceId::new("test-node"));
    assert!(!config.enabled);
    assert_eq!(config.isolation, RemoteIsolation::Sandbox);
    assert_eq!(config.per_user_sessions, 2);
    assert_eq!(config.per_node_sessions, 8);
    assert_eq!(config.wall_clock.as_secs(), 1800);
    assert_eq!(config.approval_timeout.as_secs(), 900);
    let id = ContextId::generate();
    assert_eq!(
        config.session_root(&id),
        Path::new("/data/remote-sessions").join(id.as_str())
    );
}

#[tokio::test]
async fn control_for_a_session_not_running_on_this_node_is_refused() {
    let sessions = RemoteSessions::new(1);
    let refused = sessions
        .deliver(&ContextId::generate(), DeviceControl::Cancel, None)
        .await;
    assert!(refused.is_err());
    assert_eq!(sessions.running(), 0);
}

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

pub(crate) async fn checked_out() -> (tempfile::TempDir, SessionDirs) {
    let dir = tempfile::tempdir().unwrap();
    let dirs = SessionDirs::under(dir.path().join("session"));
    std::fs::create_dir_all(&dirs.workspace).unwrap();
    git(&dirs.workspace, &["init", "-q"]);
    std::fs::write(dirs.workspace.join("README"), "one\n").unwrap();
    git(&dirs.workspace, &["add", "README"]);
    git(&dirs.workspace, &["commit", "-q", "-m", "first"]);
    seal_base(
        &dirs,
        &RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout,
    )
    .await
    .unwrap();
    (dir, dirs)
}

#[tokio::test]
async fn a_hostile_git_config_in_the_workspace_runs_nothing_on_the_host() {
    let (dir, dirs) = checked_out().await;
    let marker = dir.path().join("ran");
    let hook = format!("touch {}", marker.display());
    let config = dirs.workspace.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str(&format!(
        "[core]\n\tfsmonitor = \"{hook}; false\"\n[filter \"x\"]\n\tclean = \"{hook}; cat\"\n\tsmudge = cat\n[diff \"x\"]\n\ttextconv = \"{hook}; cat\"\n"
    ));
    std::fs::write(&config, text).unwrap();
    std::fs::write(dirs.workspace.join(".gitattributes"), "* filter=x diff=x\n").unwrap();
    std::fs::write(dirs.workspace.join("README"), "two\n").unwrap();
    let bytes = write_patch(&dirs).await.unwrap();
    assert!(bytes > 0);
    assert!(!marker.exists(), "the role's git config ran on the host");
    let patch = std::fs::read_to_string(dirs.patch()).unwrap();
    assert!(patch.contains("+two"), "{patch}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_patch_path_planted_as_a_link_is_never_written_through() {
    let (dir, dirs) = checked_out().await;
    let victim = dir.path().join("authorized_keys");
    std::fs::write(&victim, "kept\n").unwrap();
    std::os::unix::fs::symlink(&victim, dirs.patch()).unwrap();
    std::fs::write(dirs.workspace.join("README"), "two\n").unwrap();
    assert!(write_patch(&dirs).await.is_err());
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept\n");
}

#[tokio::test]
async fn a_clone_url_is_refused_unless_public_https_without_credentials() {
    for refused in [
        "http://example.com/repo.git",
        "https://user:secret@example.com/repo.git",
        "https://token@example.com/repo.git",
        "https://127.0.0.1/repo.git",
        "https://localhost:5432/repo.git",
        "https://10.1.2.3/repo.git",
        "https://169.254.169.254/latest/meta-data",
        "https://[::1]/repo.git",
        "https://[fd00::1]/repo.git",
        "https://192.168.0.10/repo.git",
        "https://example.com/repo.git?x=1",
        "ssh://git@example.com/repo.git",
        "file:///etc/passwd",
        "https://exa mple.com/repo.git",
    ] {
        assert!(
            matches!(
                vet_repository(refused).await,
                Err(RemoteStartError::InvalidCheckout { .. })
            ),
            "{refused} was not refused"
        );
    }
    let vetted = vet_repository("https://93.184.215.14/repo.git")
        .await
        .unwrap();
    assert_eq!(vetted.port, 443);
}

#[tokio::test]
async fn a_checkout_copy_past_its_size_bound_fails_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = SessionDirs::under(dir.path().join("session"));
    std::fs::create_dir_all(dirs.workspace.join(".git")).unwrap();
    std::fs::write(dirs.workspace.join(".git/objects"), vec![0_u8; 4096]).unwrap();
    let mut limits =
        RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout;
    limits.max_bytes = 1024;
    let refused = seal_base(&dirs, &limits).await.unwrap_err();
    assert!(
        matches!(
            refused,
            RemoteStartError::CheckoutTooLarge { limit_bytes: 1024 }
        ),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_checkout_copy_past_its_timeout_fails_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = SessionDirs::under(dir.path().join("session"));
    std::fs::create_dir_all(dirs.workspace.join(".git")).unwrap();
    std::fs::write(dirs.workspace.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let mut limits =
        RemoteRuntimeConfig::provisional(dir.path(), InstanceId::new("test-node")).checkout;
    limits.timeout = std::time::Duration::ZERO;
    let refused = seal_base(&dirs, &limits).await.unwrap_err();
    assert!(
        matches!(refused, RemoteStartError::CheckoutTimedOut { seconds: 0 }),
        "{refused:?}"
    );
}

#[test]
fn a_git_too_old_to_pin_the_clone_address_is_refused() {
    for supported in [
        "git version 2.37.0",
        "git version 2.43.0",
        "git version 3.0.1",
    ] {
        assert!(resolve_pin_supported(supported), "{supported}");
    }
    for refused in ["git version 2.36.9", "git version 1.9.5", "", "not git"] {
        assert!(!resolve_pin_supported(refused), "{refused:?}");
    }
}

#[tokio::test]
async fn a_patch_larger_than_its_cap_is_not_left() {
    let (_dir, dirs) = checked_out().await;
    let mut state = 0x2545_f491_u64;
    let noise: Vec<u8> = (0..65 * 1024 * 1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect();
    std::fs::write(dirs.workspace.join("noise.bin"), noise).unwrap();
    let refused = write_patch(&dirs).await.unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::InvalidData, "{refused}");
    assert!(!dirs.patch().exists(), "no partial patch is left");
}
