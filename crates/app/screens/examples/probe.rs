//! Names every type this crate exports, so a phone-target check of the
//! examples fails when a change drags the engine or the client back in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::session::diff::Patch;
use systemprompt_models::session::time::Ago;
use systemprompt_models::session::transcript::{
    HistoryWindow, Outcome, Phase, TodoLine, TodoProgress, ToolKind, ToolSummary,
};
use systemprompt_screens::SessionId;
use systemprompt_screens::brain::{
    ActionOutcome, Availability, BrainFailure, Contents, Decision, DecisionOutcome, FactAction,
    FactDetail, FactFilter, FactListing, FilterError, LatestReplies, Load, ProposalInbox,
};
use systemprompt_screens::governance::{Fix, InstanceAction, InstanceName, SyncFailure, SyncLine};
use systemprompt_screens::states::{ScreenState, ScreenStates};

fn contents<C: Contents>(value: &C) -> bool {
    value.is_empty()
}

fn state<M: ScreenStates>(model: &M) -> ScreenState {
    model.screen_state()
}

fn main() {
    let names = [
        std::any::type_name::<SessionId>(),
        std::any::type_name::<(
            ActionOutcome,
            Availability,
            BrainFailure,
            Decision,
            DecisionOutcome,
        )>(),
        std::any::type_name::<(FactAction, FactDetail, FactFilter, FactListing, FilterError)>(),
        std::any::type_name::<(LatestReplies, ProposalInbox, Patch)>(),
        std::any::type_name::<(Ago, Fix, InstanceAction, InstanceName, SyncFailure)>(),
        std::any::type_name::<(Outcome, Phase, TodoLine, TodoProgress, ToolKind)>(),
    ];
    let states = [
        state(&Load::<Vec<u8>>::Loading),
        state(&SyncLine::Syncing),
        state(&HistoryWindow::default()),
        state(&ToolSummary {
            kind: ToolKind::Shell,
            name: String::new(),
            subject: None,
            title: None,
            phase: Phase::Pending,
            duration_ms: None,
        }),
    ];
    assert!(contents(&Vec::<u8>::new()));
    assert_eq!(names.len() + states.len(), 10);
}
