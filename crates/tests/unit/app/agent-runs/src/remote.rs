use std::path::Path;

use systemprompt_agent_runs::remote::mode_report;
use systemprompt_agent_runs::{RemoteRuntimeConfig, RemoteSessions, SessionRuntime};
use systemprompt_identifiers::ContextId;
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
    let config = RemoteRuntimeConfig::provisional(Path::new("/data"));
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
