//! The question tool: asks the user one to four questions, multiple-choice or
//! free-text, through the shell and waits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::prompt::engine_tools::{QUESTION_DESCRIPTION, check_questions, question_schema};
use crate::prompt::tool_names::QUESTION;
use crate::tools::{PermissionRequest, Tool, ToolContext, ToolError, ToolOutput};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use systemprompt_identifiers::engine::QuestionId;

use crate::run::events::{Question, QuestionAsk};
use crate::run::inner::Inner;

pub(crate) struct QuestionTool {
    inner: Arc<Inner>,
}

impl QuestionTool {
    pub(crate) const fn new(inner: Arc<Inner>) -> Self {
        Self { inner }
    }
}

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
        let ask = QuestionAsk {
            id: QuestionId::mint(self.inner.store.ids()),
            session: ctx.session_id.clone(),
            call_id: ctx.call_id.clone(),
            questions: input.questions.clone(),
        };
        let answers = match self
            .inner
            .asks
            .question(&self.inner, ask, &ctx.cancel)
            .await
        {
            None => return Err(ToolError::Aborted),
            Some(None) => return Err(ToolError::Rejected),
            Some(Some(answers)) => answers,
        };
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
            format!("{}\nAnswer: {shown}", question.question)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}
