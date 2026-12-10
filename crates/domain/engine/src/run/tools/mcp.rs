//! MCP server tools offered to the model under their qualified names. A tool
//! of a managed server names that server and its own tool name when a call
//! to it is held for the user. A completed step carries the step metadata the
//! server declared for the tool beside the engine's own keys, which it never
//! replaces, and what the result declared it references (the list under
//! `REFERENCES_META_KEY` of its `_meta`) under `REFERENCES_STEP_KEY`. A call
//! its server refuses until the owner allows it ([`APPROVAL_REQUIRED`]) is put
//! to the owner and, once allowed, sent again naming the held call. A call its
//! server answers pending, held at the instance for the signed-in person, is
//! put to them the same way: the request carries the instance's held call under
//! [`HELD_CALL_META_KEY`] in its details, so the host records their decision at
//! the instance before it answers, and the call is sent again with the same
//! arguments.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::mcp::{McpError, McpManager, McpTool};
use crate::tools::{
    Attachment, Keep, OutputLimits, Spill, Tool, ToolContext, ToolError, ToolOutput,
    truncate_output,
};
use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_identifiers::McpToolName;
use systemprompt_models::session::permission::PermissionRequest;
use systemprompt_models::sessions::{
    APPROVAL_REQUIRED, HELD_CALL_META_KEY, HeldTarget, REFERENCES_STEP_KEY,
};

const APPROVAL_PENDING: &str = "approval_pending";
const APPROVAL_PREFIX: &str = "approval_";

enum OwnerAsk {
    Required,
    Pending(Option<String>),
}

pub(crate) struct McpToolAdapter {
    manager: McpManager,
    tool: McpTool,
}

impl McpToolAdapter {
    pub(crate) const fn new(manager: McpManager, tool: McpTool) -> Self {
        Self { manager, tool }
    }

    // JSON: the request put to the owner, showing the arguments the call runs with.
    fn owner_request(&self, input: &Value, instance_call: Option<&str>) -> PermissionRequest {
        let mut metadata = input.clone();
        if let (Value::Object(fields), Some(call)) = (&mut metadata, instance_call) {
            fields.insert(
                HELD_CALL_META_KEY.to_owned(),
                Value::String(call.to_owned()),
            );
        }
        PermissionRequest {
            permission: self.tool.qualified_name.clone(),
            patterns: vec!["*".to_owned()],
            always: Vec::new(),
            title: format!("Run {}", self.tool.title),
            metadata,
        }
    }

    fn call_error(&self, error: McpError) -> ToolError {
        match error {
            McpError::Cancelled => ToolError::Aborted,
            other => {
                // Why: the sentence is all the model and the transcript read
                // of a failed call, so it carries the cause; a server's own
                // error is its message alone, without the JSON-RPC code.
                let (cause, approval) = match &other {
                    McpError::Rpc { message, data, .. } => (
                        message.clone(),
                        reason(data.as_deref()).is_some_and(|r| r.starts_with(APPROVAL_PREFIX)),
                    ),
                    _ => (crate::mcp::describe(&other), false),
                };
                // Why: an approval answer is about the person, not a fault of
                // the server, so it is not worded as one.
                let message = if approval {
                    cause
                } else {
                    format!(
                        "the {} server could not run {}: {cause}",
                        self.tool.server, self.tool.name
                    )
                };
                ToolError::caused(message, other)
            },
        }
    }
}

// JSON: the `data` of a JSON-RPC error, whose `reason` names why a call was
// refused.
fn reason(data: Option<&Value>) -> Option<&str> {
    data?.get("reason").and_then(Value::as_str)
}

fn owner_ask(error: &McpError, held: bool) -> Option<OwnerAsk> {
    let McpError::Rpc { data, .. } = error else {
        return None;
    };
    match reason(data.as_deref())? {
        APPROVAL_REQUIRED if !held => Some(OwnerAsk::Required),
        APPROVAL_PENDING => Some(OwnerAsk::Pending(
            data.as_deref()
                .and_then(|d| d.get("call_id"))
                .and_then(Value::as_str)
                .map(str::to_owned),
        )),
        _ => None,
    }
}

#[async_trait]
impl Tool for McpToolAdapter {
    #[expect(
        clippy::misnamed_getters,
        reason = "an MCP tool is offered to the model under its server-qualified name"
    )]
    fn name(&self) -> &str {
        &self.tool.qualified_name
    }

    fn description(&self) -> String {
        if self.tool.description.trim().is_empty() {
            format!(
                "The {} tool of the {} MCP server.",
                self.tool.name, self.tool.server
            )
        } else {
            self.tool.description.clone()
        }
    }

    // JSON: the server's own input schema for the tool, sent to the model as it is.
    fn schema(&self) -> Value {
        self.tool.input_schema.clone()
    }

    fn held_target(&self) -> Option<HeldTarget> {
        Some(HeldTarget {
            server: self.tool.server_id.clone()?,
            tool: McpToolName::try_new(self.tool.name.as_str()).ok()?,
        })
    }

    // JSON: the object the model wrote, passed to the server as the tool's
    // arguments.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        ctx.ensure_live()?;
        let name = &self.tool.qualified_name;
        let held = ctx.gate.held().then_some(&ctx.call_id);
        let first = self
            .manager
            .call(name, input.clone(), held, ctx.cancel.clone())
            .await;
        let asked = first
            .as_ref()
            .err()
            .and_then(|error| owner_ask(error, held.is_some()));
        let result = match (first, asked) {
            (Err(_), Some(ask)) => {
                let instance_call = match &ask {
                    OwnerAsk::Required => None,
                    OwnerAsk::Pending(call) => call.as_deref(),
                };
                ctx.gate
                    .ask_owner(self.owner_request(&input, instance_call))
                    .await?;
                self.manager
                    .call(name, input, Some(&ctx.call_id), ctx.cancel.clone())
                    .await
                    .map_err(|error| self.call_error(error))?
            },
            (other, _) => other.map_err(|error| self.call_error(error))?,
        };
        let limits = OutputLimits::default();
        let truncated = truncate_output(
            &*ctx.environment,
            result.text,
            limits,
            Keep::Head,
            Spill {
                dir: &ctx.data_dir,
                name,
            },
        )
        .await;
        if result.is_error {
            return Err(ToolError::failed(truncated.text));
        }
        let title = self.tool.title.clone();
        let mut metadata = json!({
            "server": self.tool.server,
            "tool": self.tool.name,
            "title": self.tool.title,
            "truncated": truncated.truncated,
            "structured": result.structured,
        });
        if let Value::Object(fields) = &mut metadata {
            if let Some(references) = result.references {
                fields.insert(REFERENCES_STEP_KEY.to_owned(), references);
            }
            for (key, value) in &self.tool.step_metadata {
                fields.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
        let mut output = ToolOutput::new(title, truncated.text).with_metadata(metadata);
        for attachment in result.attachments {
            let data = attachment.data;
            let attachment = Attachment {
                mime: attachment.mime_type,
                filename: None,
                data,
            };
            output = output.with_attachment(attachment);
        }
        Ok(output)
    }
}
