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
use systemprompt_screens::file_search::{FileMatch, FileResults, FileSearch};
use systemprompt_screens::frame::{FrameModel, MainArea, ProjectEntry, Route, TitleBarModel};
use systemprompt_screens::governance::{Fix, InstanceAction, InstanceName, SyncFailure, SyncLine};
use systemprompt_screens::modes::{ModeChoice, ModePicker};
use systemprompt_screens::pickers::{PickerEntry, PickerList};
use systemprompt_screens::session_header::{ChangeSummary, HeaderState, RunPhase, SessionHeader};
use systemprompt_screens::sidebar::{
    DayBucket, EmptyList, RowNotice, SessionEntry, SessionRow, SidebarModel, SidebarRow,
};
use systemprompt_screens::size_class::SizeClass;
use systemprompt_screens::states::{ScreenState, ScreenStates};
use systemprompt_screens::suggestions::{
    Suggestion, SuggestionAction, SuggestionSource, Suggestions,
};
use systemprompt_screens::window_restore::WindowRestore;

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
        std::any::type_name::<(LatestReplies, ProposalInbox, Patch, FileMatch, FileResults)>(),
        std::any::type_name::<(
            FrameModel<u8>,
            MainArea<u8>,
            ProjectEntry,
            Route<u8>,
            TitleBarModel,
        )>(),
        std::any::type_name::<(Ago, Fix, InstanceAction, InstanceName, SyncFailure)>(),
        std::any::type_name::<(
            ModeChoice,
            PickerEntry<u8>,
            ChangeSummary,
            RunPhase,
            SessionHeader,
        )>(),
        std::any::type_name::<(
            DayBucket,
            EmptyList,
            RowNotice,
            SessionEntry,
            SessionRow,
            SidebarRow,
        )>(),
        std::any::type_name::<(SizeClass, Suggestion, SuggestionAction, SuggestionSource)>(),
        std::any::type_name::<(
            Outcome,
            Phase,
            TodoLine,
            TodoProgress,
            ToolKind,
            WindowRestore,
        )>(),
    ];
    let states = [
        state(&SidebarModel::Empty(EmptyList::Loading)),
        state(&HeaderState::Loading),
        state(&Load::<Vec<u8>>::Loading),
        state(&SyncLine::Syncing),
        state(&ModePicker::Loading),
        state(&PickerList::<u8>::Loading),
        state(&Suggestions::Loading),
        state(&FileSearch::Searching {
            query: String::new(),
        }),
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
    assert_eq!(names.len() + states.len(), 20);
}
