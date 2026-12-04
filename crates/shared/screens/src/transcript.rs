//! The screen states of the transcript's session read models: the history
//! window and a tool call's row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::session::transcript::{HistoryWindow, Outcome, Phase, ToolSummary};

use crate::states::{ScreenState, ScreenStates};

impl ScreenStates for HistoryWindow {
    const STATES: &'static [ScreenState] = &[
        ScreenState::Loading,
        ScreenState::Empty,
        ScreenState::Partial,
        ScreenState::Ready,
    ];

    fn screen_state(&self) -> ScreenState {
        if self.loading_earlier && self.shown == 0 {
            ScreenState::Loading
        } else if self.shown == 0 && self.earlier == 0 {
            ScreenState::Empty
        } else if self.has_earlier() {
            ScreenState::Partial
        } else {
            ScreenState::Ready
        }
    }
}

impl ScreenStates for ToolSummary {
    const STATES: &'static [ScreenState] = &[
        ScreenState::Streaming,
        ScreenState::Denied,
        ScreenState::Error,
        ScreenState::Ready,
    ];

    fn screen_state(&self) -> ScreenState {
        match &self.phase {
            Phase::Pending | Phase::Running => ScreenState::Streaming,
            Phase::Done => ScreenState::Ready,
            Phase::Failed(
                Outcome::PolicyDenied(_) | Outcome::RuleDenied(_) | Outcome::Rejected(_),
            ) => ScreenState::Denied,
            Phase::Failed(Outcome::Aborted | Outcome::Error(_)) => ScreenState::Error,
        }
    }
}
