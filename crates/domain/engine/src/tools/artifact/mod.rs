//! The artifact tools: the model creates and revises typed artifacts (text,
//! tables, lists, charts and forms) that the working pane beside the chat
//! renders and updates live.
//!
//! Both tools write through an [`ArtifactSink`], implemented by the engine on
//! top of its store, which also keeps the `artifact` part on the calling
//! assistant message. `crate::run::artifact::extension` contributes the
//! pair as an engine extension over a sink.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod create;
mod update;

use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_identifiers::ArtifactId;
use systemprompt_identifiers::engine::{MessageId, SessionId};
use systemprompt_models::session::{Artifact, ArtifactBody};

use crate::tools::error::ToolError;

pub use create::ArtifactCreateTool;
pub use update::ArtifactUpdateTool;

/// A new artifact, made by the model on `message_id`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewArtifact {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub title: String,
    pub body: ArtifactBody,
}

/// A versioned replacement of an artifact's body (and title when set), shown
/// on `message_id`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtifactRevision {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub artifact_id: ArtifactId,
    pub base_version: u32,
    pub title: Option<String>,
    pub body: ArtifactBody,
}

/// What a revision came to: written, or refused because the artifact moved
/// past the version the model started from.
#[derive(Debug, Clone, PartialEq)]
pub enum RevisionOutcome {
    Updated(Artifact),
    Stale { current_version: u32 },
}

/// Stores artifacts, held by the artifact tools as `dyn ArtifactSink`.
/// Implemented by the engine on top of its store.
#[async_trait]
pub trait ArtifactSink: Send + Sync {
    async fn create(&self, artifact: NewArtifact) -> Result<Artifact, ToolError>;
    async fn revise(&self, revision: ArtifactRevision) -> Result<RevisionOutcome, ToolError>;
}

const BODY_SHAPES: &str = "The body is one of these objects, chosen by `type`:\n\
     - {\"type\": \"text\", \"markdown\": \"...\"}\n\
     - {\"type\": \"table\", \"columns\": [{\"key\": \"region\", \"label\": \"Region\", \"numeric\": false}], \
     \"rows\": [[\"EMEA\", 12.5, true, null]]}: every row holds one cell per column in column order; a cell is \
     a string, number, boolean or null\n\
     - {\"type\": \"list\", \"items\": [{\"title\": \"...\", \"detail\": \"...\", \"done\": false}]}: \
     detail and done are optional; set done on every item for a checklist\n\
     - {\"type\": \"chart\", \"kind\": \"bar\" | \"line\" | \"pie\", \"x_label\": \"...\", \"y_label\": \"...\", \
     \"series\": [{\"name\": \"Revenue\", \"points\": [{\"label\": \"Q1\", \"value\": 4.2}]}]}\n\
     - {\"type\": \"form\", \"fields\": [{\"key\": \"email\", \"label\": \"Email\", \"kind\": {\"type\": \"text\"}, \
     \"required\": true, \"placeholder\": \"...\"}], \"submit_label\": \"Send\"}: a field kind is text, \
     multiline, number, checkbox or {\"type\": \"select\", \"options\": [\"a\", \"b\"]}; the person's \
     submission comes back to you as a message";

fn check_body(body: &ArtifactBody) -> Result<(), ToolError> {
    if let ArtifactBody::Table { columns, rows } = body
        && let Some((index, row)) = rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.len() != columns.len())
    {
        return Err(ToolError::invalid(format!(
            "row {index} has {} cells but the table has {} columns",
            row.len(),
            columns.len()
        )));
    }
    Ok(())
}

// JSON: what the shell renders for an artifact call.
fn metadata(artifact: &Artifact) -> Value {
    json!({
        "artifact_id": artifact.id,
        "kind": artifact.kind().as_str(),
        "title": artifact.title,
        "version": artifact.version,
    })
}
