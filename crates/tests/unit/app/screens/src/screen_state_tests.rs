//! The screen state each model is in, always one it declares.

use systemprompt_models::brain::BrainFact;
use systemprompt_models::session::time::Ago;
use systemprompt_models::session::transcript::{Outcome, Phase, ToolKind, ToolSummary};
use systemprompt_screens::brain::{BrainFailure, Load};
use systemprompt_screens::governance::{SyncFailure, SyncLine};
use systemprompt_screens::states::{ScreenState, ScreenStates};

fn declared<M: ScreenStates>(model: &M) -> ScreenState {
    let state = model.screen_state();
    assert!(M::STATES.contains(&state), "{state:?} is not declared");
    state
}

#[test]
fn a_brain_read_is_denied_offline_empty_or_ready() {
    assert_eq!(
        declared(&Load::<Vec<BrainFact>>::Idle),
        ScreenState::Loading
    );
    assert_eq!(
        declared(&Load::<Vec<BrainFact>>::Loading),
        ScreenState::Loading
    );
    assert_eq!(
        declared(&Load::<Vec<BrainFact>>::Ready(Vec::new())),
        ScreenState::Empty
    );
    assert_eq!(
        declared(&Load::<Vec<BrainFact>>::Failed(BrainFailure::Forbidden)),
        ScreenState::Denied
    );
    assert_eq!(
        declared(&Load::<Vec<BrainFact>>::Failed(BrainFailure::Unreachable)),
        ScreenState::Offline
    );
    assert_eq!(
        declared(&Load::<Vec<BrainFact>>::Failed(BrainFailure::Conflict)),
        ScreenState::Error
    );
}

fn tool(phase: Phase) -> ToolSummary {
    ToolSummary {
        kind: ToolKind::Shell,
        name: "shell".to_owned(),
        subject: None,
        title: None,
        phase,
        duration_ms: None,
    }
}

#[test]
fn a_tool_row_streams_until_it_ends_denied_failed_or_done() {
    assert_eq!(declared(&tool(Phase::Pending)), ScreenState::Streaming);
    assert_eq!(declared(&tool(Phase::Running)), ScreenState::Streaming);
    assert_eq!(declared(&tool(Phase::Done)), ScreenState::Ready);
    for refusal in [
        Outcome::PolicyDenied(String::new()),
        Outcome::RuleDenied(String::new()),
        Outcome::Rejected(None),
    ] {
        assert_eq!(declared(&tool(Phase::Failed(refusal))), ScreenState::Denied);
    }
    assert_eq!(
        declared(&tool(Phase::Failed(Outcome::Aborted))),
        ScreenState::Error
    );
}

#[test]
fn a_sync_line_names_offline_stale_and_denied() {
    let failed = |kind| SyncLine::Failed {
        kind,
        ago: Ago::JustNow,
    };
    assert_eq!(declared(&SyncLine::Syncing), ScreenState::Loading);
    assert_eq!(declared(&SyncLine::Waiting), ScreenState::Loading);
    assert_eq!(declared(&SyncLine::SignedOut), ScreenState::Denied);
    assert_eq!(declared(&failed(SyncFailure::Refused)), ScreenState::Denied);
    assert_eq!(
        declared(&failed(SyncFailure::Unreachable)),
        ScreenState::Offline
    );
    assert_eq!(declared(&SyncLine::NoSync), ScreenState::Stale);
    assert_eq!(declared(&failed(SyncFailure::Stale)), ScreenState::Stale);
    assert_eq!(declared(&failed(SyncFailure::Service)), ScreenState::Error);
    assert_eq!(
        declared(&failed(SyncFailure::HostNotEnabledForUser)),
        ScreenState::Denied
    );
    assert_eq!(
        declared(&failed(SyncFailure::HostWithheld)),
        ScreenState::Error
    );
    assert_eq!(
        declared(&SyncLine::Synced {
            ago: Ago::Minutes(2)
        }),
        ScreenState::Ready
    );
}
