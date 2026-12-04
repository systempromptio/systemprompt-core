//! Creating an artifact answers its id and version 1, which the model needs
//! for every later update.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use systemprompt_models::session::ArtifactBody;

use super::{ArtifactSink, BODY_SHAPES, NewArtifact, check_body, metadata};
use crate::tools::contract::{Tool, ToolContext, ToolOutput};
use crate::tools::error::ToolError;
use crate::tools::repair::parse_input;

/// Creates an artifact and shows it on the current assistant message.
#[derive(Clone)]
pub struct ArtifactCreateTool {
    sink: Arc<dyn ArtifactSink>,
}

impl fmt::Debug for ArtifactCreateTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArtifactCreateTool").finish_non_exhaustive()
    }
}

impl ArtifactCreateTool {
    pub const fn new(sink: Arc<dyn ArtifactSink>) -> Self {
        Self { sink }
    }
}

#[derive(Debug, Deserialize)]
struct Input {
    title: String,
    body: ArtifactBody,
}

#[async_trait]
impl Tool for ArtifactCreateTool {
    fn name(&self) -> &str {
        crate::tools::names::ARTIFACT_CREATE
    }

    fn description(&self) -> String {
        format!(
            "Create an artifact: a text document, table, list, chart or form shown in the working pane \
             beside the chat, where the person looks at it and asks you to refine it. Use it for \
             structured results the person will read, compare, sort or fill in (a comparison table, \
             a plan as a checklist, figures as a chart, questions as a form) rather than writing them \
             into your reply; keep short answers in the reply. The result names the artifact id and \
             version 1; change the artifact later with artifact_update instead of creating another.\n\n\
             {BODY_SHAPES}"
        )
    }

    // JSON: the tool's input schema, sent to the model as JSON Schema; the body
    // part is derived from the artifact types.
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "title": {"type": "string", "description": "A short title shown above the artifact."},
                "body": ArtifactBody::input_schema()
            },
            "required": ["title", "body"]
        })
    }

    // JSON: the object the model wrote, checked against the schema above.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let input: Input = parse_input(&self.schema(), input)?;
        let title = input.title.trim();
        if title.is_empty() {
            return Err(ToolError::invalid("the artifact needs a non-empty title"));
        }
        check_body(&input.body)?;
        let artifact = self
            .sink
            .create(NewArtifact {
                session_id: ctx.session_id.clone(),
                message_id: ctx.message_id.clone(),
                title: title.to_owned(),
                body: input.body,
            })
            .await?;
        let output = format!(
            "Created {} artifact {} at version {}. To change it, call artifact_update with \
             artifact_id {} and base_version {}.",
            artifact.kind().as_str(),
            artifact.id,
            artifact.version,
            artifact.id,
            artifact.version
        );
        Ok(ToolOutput::new(artifact.title.clone(), output).with_metadata(metadata(&artifact)))
    }
}
