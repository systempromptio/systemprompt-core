//! The phone's model of a paired desktop's sessions: the grouping rules that
//! turn an engine transcript into what a phone shows.
//!
//! A port of the `DynWork` phone model (`packages/mobile-model`) over core's
//! transcript types instead of `OpenCode`'s. [`PairedModel`] holds what the
//! desktop sent ([`PairedEvent`]); [`PairedModel::sessions`] and
//! [`PairedModel::session`] project it into the list and one session's
//! turns, tool groups, collapsed runs, pending questions and approvals.
//!
//! | `DynWork` (`OpenCode`) | here (`systemprompt_models::session`) |
//! | --- | --- |
//! | session info | `Session`; cost and tokens summed from its replies' `Usage` |
//! | user message | non-system `UserMessage` with `Text` and `File` parts |
//! | assistant message | non-system `AssistantMessage` and its parts |
//! | text, reasoning content | `PartBody::Text`, `PartBody::Reasoning` (duration from the part's times) |
//! | tool content and state | `PartBody::Tool` and `ToolState`; output is `Completed::output` |
//! | tool `subagent`, `todowrite` | tool `task`, `todo`; the child in metadata `session_id` |
//! | compaction message | a system user message with `PartBody::Compaction` and the system reply holding the summary |
//! | idle message | [`PairedEvent::TurnEnded`] after a message |
//! | synthetic report | [`PairedEvent::Reported`] after a message |
//! | assistant `retry` | [`PairedEvent::Retrying`] |
//! | session busy and outcome | [`PairedEvent::Status`] |
//! | permission request and reply | [`PairedEvent::PermissionAsked`], [`PairedEvent::PermissionReplied`] |
//! | form of a question | [`PairedEvent::QuestionAsked`], [`PairedEvent::QuestionSettled`] |
//! | error `type` | `MessageErrorKind` in snake case |
//! | user-run shell message | not carried: core's store has none |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod blocks;
mod cards;
mod project;
mod reduce;
mod reports;
mod rules;
mod state;
mod turns;
mod view;
mod view_cards;

pub use rules::{PairedRoute, paired_label, paired_route};
pub use state::{
    PairedAsk, PairedEvent, PairedModel, PairedOutcome, PairedPermission, PairedReply,
    PairedReportSource, PairedReportState, PairedSettle,
};
pub use view::{
    PairedBackground, PairedBackgroundItem, PairedBackgroundKind, PairedCache, PairedContext,
    PairedCounts, PairedPrompt, PairedRow, PairedSession, PairedStatus, PairedTokens, PairedTurn,
    PairedTurnStatus, PairedUsage,
};
pub use view_cards::{
    PairedApproval, PairedBlock, PairedChoice, PairedCompaction, PairedCompactionReason,
    PairedDiffFile, PairedFileChange, PairedQuestion, PairedQuestionStatus, PairedSubagentState,
    PairedTodo, PairedTodoStatus, PairedTool, PairedToolStatus,
};
