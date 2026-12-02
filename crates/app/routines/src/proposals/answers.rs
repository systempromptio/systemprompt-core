//! What the window answers a tool with once the person decided, as the tools'
//! texts say it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::desk::ProposalDesk;
use crate::model::{ChatAnswerAccepted, ChatRequestId, ChatRequestKind};

pub const SETTINGS_CONFIRMED: &str = "The user confirmed the change.";

pub const fn cancelled_text(kind: ChatRequestKind) -> &'static str {
    match kind {
        ChatRequestKind::Propose => {
            "The user cancelled: nothing was created. Ask what to change before proposing again."
        },
        ChatRequestKind::Update => {
            "The user cancelled: the task was not changed. Ask what to change before proposing again."
        },
        ChatRequestKind::Delete => "The user cancelled: the task was not deleted.",
        ChatRequestKind::Run => "The user cancelled: the task did not run.",
        ChatRequestKind::Settings => "The user cancelled: the setting was not changed.",
        ChatRequestKind::Pause => "The user cancelled: the task was not paused.",
        ChatRequestKind::Resume => "The user cancelled: the task was not resumed.",
        ChatRequestKind::List
        | ChatRequestKind::Running
        | ChatRequestKind::Events
        | ChatRequestKind::Get => "The user cancelled.",
    }
}

pub fn created_text(summary: &str) -> String {
    format!("Created the task. It is in Tasks.\n{summary}")
}

pub fn changed_text(subject: &str, lines: &[String]) -> String {
    format!("Changed {subject}:\n{}", lines.join("\n"))
}

pub fn started_text(subject: &str) -> String {
    format!("Started {subject}. Its run is in Tasks.")
}

pub fn deleted_text(subject: &str) -> String {
    format!("Deleted {subject}. Its past runs stay in Tasks.")
}

pub fn failed_text(what: &str, reason: &str) -> String {
    format!("The task could not be {what}: {reason}")
}

impl ProposalDesk {
    pub fn decline(&self, id: ChatRequestId, kind: ChatRequestKind) -> ChatAnswerAccepted {
        self.reject(id, cancelled_text(kind))
    }
}
