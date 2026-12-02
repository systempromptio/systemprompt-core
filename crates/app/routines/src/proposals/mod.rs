//! Routines from a conversation: the agent proposes, the person decides.
//!
//! The scheduled-task tools ([`routine_tools`]) turn a model's call into a
//! [`ChatRequest`](crate::model::ChatRequest) on the [`ProposalDesk`], where
//! the window shows it as a card ([`DeskEvent`]) and answers it with
//! [`ProposalDesk::accept`] or [`ProposalDesk::reject`]. A change is shown
//! field by field ([`diff`]) and applied with [`apply`]. The tools are
//! registered by the host, not here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod answers;
mod desk;
mod diff;
mod tools;

pub use answers::{
    SETTINGS_CONFIRMED, cancelled_text, changed_text, created_text, deleted_text, failed_text,
    started_text,
};
pub use desk::{DeskEvent, ProposalDesk, ProposalError};
pub use diff::{FieldChange, ProposalField, apply, compare, diff};
pub use tools::{
    CLOSED, ProposalRequestError, QUICK_WAIT, TOOL_SPECS, ToolSpec, description_of, request_of,
    routine_tools, settle,
};
