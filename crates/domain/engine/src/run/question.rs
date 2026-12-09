//! The question tool: asks the user one to four questions, multiple-choice or
//! free-text, through the shell and waits.
//!
//! [`extension`] contributes it as an engine extension. The questions reach the
//! user through the calling tool's permission gate, so the tool holds no engine
//! state, and the engine never offers it to a subagent's session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::prompt::deferred::CORE_GROUP;
use crate::prompt::engine_tools::{QUESTION_DESCRIPTION, check_questions, question_schema};
use crate::prompt::tool_names::QUESTION;
use crate::run::extension::{EngineExtension, ExtensionMetadata, ExtensionTool};
use crate::tools::{Tool, ToolContext, ToolError, ToolOutput};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use systemprompt_identifiers::extension_id;
use systemprompt_models::session::permission::PermissionRequest;
use systemprompt_models::session::run::Question;

pub fn extension() -> Arc<dyn EngineExtension> {
    Arc::new(QuestionExtension)
}

struct QuestionExtension;

impl EngineExtension for QuestionExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(extension_id!("question"), "Questions").mark_required()
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        vec![ExtensionTool::asking_itself(Arc::new(QuestionTool), QUESTION).in_group(CORE_GROUP)]
    }
}

struct QuestionTool;

#[derive(Debug, Deserialize)]
struct Input {
    questions: Vec<Question>,
}

#[async_trait]
impl Tool for QuestionTool {
    fn name(&self) -> &str {
        QUESTION
    }

    fn description(&self) -> String {
        QUESTION_DESCRIPTION.to_owned()
    }

    // JSON: the tool's input schema is JSON Schema, sent to the model as it is.
    fn schema(&self) -> Value {
        question_schema()
    }

    // JSON: the object the model wrote, read into this tool's input.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let input: Input =
            serde_json::from_value(input).map_err(|error| ToolError::malformed("", error))?;
        check_questions(&input.questions).map_err(|error| ToolError::malformed("", error))?;
        ctx.ask(PermissionRequest {
            permission: QUESTION.to_owned(),
            patterns: vec!["*".to_owned()],
            always: vec!["*".to_owned()],
            title: "Ask the user".to_owned(),
            metadata: json!({ "questions": input.questions.len() }),
        })
        .await?;
        let answers = ctx.ask_questions(input.questions.clone()).await?;
        let text = render(&input.questions, &answers);
        Ok(ToolOutput::new("Asked the user", text).with_metadata(json!({ "answers": answers })))
    }
}

fn render(questions: &[Question], answers: &[Vec<String>]) -> String {
    questions
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let answer = answers
                .get(index)
                .filter(|chosen| !chosen.is_empty())
                .map(|chosen| chosen.join(", "));
            let shown = answer.as_deref().unwrap_or("(no answer)");
            format!(
                "{}
Answer: {shown}",
                question.question
            )
        })
        .collect::<Vec<_>>()
        .join(
            "

",
        )
}
