//! Updates are versioned so a revision started before the person changed the
//! artifact is refused instead of overwriting their change.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use systemprompt_identifiers::ArtifactId;
use systemprompt_models::session::ArtifactBody;

use super::{ArtifactRevision, ArtifactSink, BODY_SHAPES, RevisionOutcome, check_body, metadata};
use crate::tools::contract::{Tool, ToolContext, ToolOutput};
use crate::tools::error::ToolError;
use crate::tools::repair::parse_input;

/// Replaces an artifact's body, refusing a stale `base_version`.
#[derive(Clone)]
pub struct ArtifactUpdateTool {
    sink: Arc<dyn ArtifactSink>,
}

impl fmt::Debug for ArtifactUpdateTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArtifactUpdateTool").finish_non_exhaustive()
    }
}

impl ArtifactUpdateTool {
    pub const fn new(sink: Arc<dyn ArtifactSink>) -> Self {
        Self { sink }
    }
}

#[derive(Debug, Deserialize)]
struct Input {
    artifact_id: ArtifactId,
    base_version: u32,
    body: ArtifactBody,
    #[serde(default)]
    title: Option<String>,
}

#[async_trait]
impl Tool for ArtifactUpdateTool {
    fn name(&self) -> &str {
        crate::tools::names::ARTIFACT_UPDATE
    }

    fn description(&self) -> String {
        format!(
            "Update an artifact made with artifact_create, shown in the working pane beside the chat. \
             Send the complete new body (it replaces the old one whole, and may change its type) and \
             base_version, the version you last created or updated. If the person or another call \
             changed it since, the update is refused with the current version: rebuild the body from \
             what you know and send it again with that version. Each update bumps the version by one. \
             Leave title out to keep it.\n\n{BODY_SHAPES}"
        )
    }

    // JSON: the tool's input schema, sent to the model as JSON Schema; the body
    // part is derived from the artifact types.
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "artifact_id": {"type": "string", "description": "The id artifact_create answered."},
                "base_version": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "The version this update starts from."
                },
                "title": {"type": "string", "description": "A new title; leave out to keep the current one."},
                "body": ArtifactBody::input_schema()
            },
            "required": ["artifact_id", "base_version", "body"]
        })
    }

    // JSON: the object the model wrote, checked against the schema above.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let input: Input = parse_input(&self.schema(), input)?;
        let title = input
            .title
            .map(|title| title.trim().to_owned())
            .filter(|title| !title.is_empty());
        check_body(&input.body)?;
        let outcome = self
            .sink
            .revise(ArtifactRevision {
                session_id: ctx.session_id.clone(),
                message_id: ctx.message_id.clone(),
                artifact_id: input.artifact_id.clone(),
                base_version: input.base_version,
                title,
                body: input.body,
            })
            .await?;
        let artifact = match outcome {
            RevisionOutcome::Updated(artifact) => artifact,
            RevisionOutcome::Stale { current_version } => {
                return Err(ToolError::invalid(format!(
                    "artifact {} is at version {current_version}, not {}; it changed since you \
                     last wrote it. Send the full body again with base_version {current_version}.",
                    input.artifact_id, input.base_version
                )));
            },
        };
        let output = format!(
            "Updated artifact {} to version {}. The next update needs base_version {}.",
            artifact.id, artifact.version, artifact.version
        );
        Ok(ToolOutput::new(artifact.title.clone(), output).with_metadata(metadata(&artifact)))
    }
}
