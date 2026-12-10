//! What a run is asked and offers, as plain data.
//!
//! The questions the model asks, how a prompt is delivered and what it carries,
//! the slash commands and the models on offer, how a refused call is marked,
//! and the keys a step states what it did under.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod denied;
mod model;
mod plan;
pub mod step;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::engine::{CallId, QuestionId, SessionId};

pub use model::{
    ApprovalStance, EffortLevel, ModelCost, ModelProtocolId, ModelProvider, ModelSpec, Supports,
};
pub use plan::{PLAN_TOOL, PlanDecision, PlanProposal};

/// One option of a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

/// One question the model asks the user. `plan` is the plan the question asks
/// about, set only by the plan tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    #[expect(
        clippy::struct_field_names,
        reason = "`question` is the key the model writes in the question tool's input"
    )]
    pub question: String,
    #[serde(default)]
    pub header: String,
    pub options: Vec<QuestionOption>,
    #[serde(default)]
    pub multiple: bool,
    // Why: a question written before the flag existed offers only its options,
    // and an unset flag is left out so the headless event lines are unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free_text: bool,
    // Why: an unset plan is left out, so a client without the field reads the
    // question it always read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<PlanProposal>,
}

/// Questions waiting for the user's answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionAsk {
    pub id: QuestionId,
    pub session: SessionId,
    pub call_id: CallId,
    pub questions: Vec<Question>,
}

/// How a prompt sent during a run reaches the model: `Steer` delivers it at the
/// next step boundary of the running turn, `Queue` as a new turn once the run
/// is idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    #[default]
    Steer,
    Queue,
}

/// A file to send with a prompt: a path (relative to the prompt's directory) or
/// a base64 data URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentInput {
    Path(PathBuf),
    DataUrl { url: String, name: Option<String> },
}

/// A slash command the shell can offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    pub description: Option<String>,
    pub builtin: bool,
}
