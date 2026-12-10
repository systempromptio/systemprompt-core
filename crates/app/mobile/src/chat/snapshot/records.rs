//! The records of what the agent put to the person and showed them: the
//! context sent beside a message, questions, desk requests, widenings, the
//! todo list, tool output, reasoning and artifacts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::{PartId, QuestionId};
use systemprompt_identifiers::{AiToolCallId, ArtifactId, CallId};
use systemprompt_models::sessions::ResourceRef;

/// Something the person had open when they wrote, sent beside the next
/// message.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatContextRef {
    pub kind: String,
    pub id: String,
    pub title: Option<String>,
}

impl From<ChatContextRef> for ResourceRef {
    fn from(context: ChatContextRef) -> Self {
        Self {
            kind: context.kind,
            id: context.id,
            title: context.title,
        }
    }
}

impl From<&ResourceRef> for ChatContextRef {
    fn from(context: &ResourceRef) -> Self {
        Self {
            kind: context.kind.clone(),
            id: context.id.clone(),
            title: context.title.clone(),
        }
    }
}

/// One option of a question.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatQuestionOption {
    pub label: String,
    pub description: String,
}

/// One question of a request: pick one (or several when `multiple`), or
/// write an answer when `free_text`. One that asks about a `plan` offers to
/// accept it or to keep planning, and takes what to change as text.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatQuestionItem {
    pub question: String,
    pub header: String,
    pub options: Vec<ChatQuestionOption>,
    pub multiple: bool,
    pub free_text: bool,
    pub plan: Option<ChatPlan>,
}

/// A plan the agent presents: its title and its text as Markdown.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatPlan {
    pub title: String,
    pub markdown: String,
}

/// Questions the agent asked, answered with `ChatConversation::answer`
/// (one list of labels or text per question, in order).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatQuestion {
    pub question_id: QuestionId,
    pub questions: Vec<ChatQuestionItem>,
}

/// A request a chat tool put on the desk (a routine proposal, a change to
/// confirm), answered with `ChatConversation::desk`. `request_json` is the
/// whole request; `summary` its kind.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatDeskRequest {
    pub request_id: String,
    pub summary: String,
    pub request_json: String,
}

/// A held call asking to widen the session's sandbox; decided in the
/// approvals slice by its `call_id`. `widening_json` names what it widens.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatWidening {
    pub call_id: CallId,
    pub widening_json: String,
}

/// One entry of the session's todo list; `status` and `priority` are the
/// engine's words (`pending`, `in_progress`, `completed`, ...).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatTodo {
    pub content: String,
    pub status: String,
    pub priority: String,
}

/// What a finished tool call returned, or the error it failed with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatToolOutput {
    pub tool_call_id: AiToolCallId,
    pub tool: String,
    pub output: String,
    pub failed: bool,
}

/// The model's reasoning for one part.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatReasoning {
    pub part_id: PartId,
    pub text: String,
}

/// An artifact the agent built or changed, at its latest version.
///
/// `body_json` is the artifact's body as the session's `ArtifactBody` JSON
/// when the session carried it and it is at most `ARTIFACT_BODY_CAP_BYTES`;
/// absent, the phone shows the reference.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatArtifact {
    pub artifact_id: ArtifactId,
    pub kind: String,
    pub title: String,
    pub version: u32,
    pub body_json: Option<String>,
}

/// One thing the session references, in the order first recorded.
///
/// `kind` is open and `id` is that kind's own; `relation` is `attached`,
/// `read`, `changed` or `made`, the strongest the session recorded.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatReference {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub relation: String,
}
