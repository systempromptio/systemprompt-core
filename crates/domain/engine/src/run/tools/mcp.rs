//! MCP server tools offered to the model under their qualified names. A tool
//! of a managed server names that server and its own tool name when a call
//! to it is held for the user. A completed step carries the step metadata the
//! server declared for the tool beside the engine's own keys, which it never
//! replaces. A call its server refuses until the owner allows it
//! ([`APPROVAL_REQUIRED`]) is put to the owner and, once allowed, sent again
//! naming the held call.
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
use systemprompt_models::sessions::{APPROVAL_REQUIRED, HeldTarget};

pub(crate) struct McpToolAdapter {
    manager: McpManager,
    tool: McpTool,
}

impl McpToolAdapter {
    pub(crate) const fn new(manager: McpManager, tool: McpTool) -> Self {
        Self { manager, tool }
    }

    // JSON: the request put to the owner, showing the arguments the call runs with.
    fn owner_request(&self, input: &Value) -> PermissionRequest {
        PermissionRequest {
            permission: self.tool.qualified_name.clone(),
            patterns: vec!["*".to_owned()],
            always: Vec::new(),
            title: format!("Run {}", self.tool.title),
            metadata: input.clone(),
        }
    }

    fn call_error(&self, error: McpError) -> ToolError {
        match error {
            McpError::Cancelled => ToolError::Aborted,
            other => {
                // Why: the sentence is all the model and the transcript read
                // of a failed call, so it carries the cause; a server's own
                // error is its message alone, without the JSON-RPC code.
                let cause = match &other {
                    McpError::Rpc { message, .. } => message.clone(),
                    _ => crate::mcp::describe(&other),
                };
                let message = format!(
                    "the {} server could not run {}: {cause}",
                    self.tool.server, self.tool.name
                );
                ToolError::caused(message, other)
            },
        }
    }
}

fn needs_owner(error: &McpError) -> bool {
    match error {
        McpError::Rpc {
            data: Some(data), ..
        } => data.get("reason").and_then(Value::as_str) == Some(APPROVAL_REQUIRED),
        _ => false,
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
        let result = match first {
            Err(error) if held.is_none() && needs_owner(&error) => {
                ctx.gate.ask_owner(self.owner_request(&input)).await?;
                self.manager
                    .call(name, input, Some(&ctx.call_id), ctx.cancel.clone())
                    .await
                    .map_err(|error| self.call_error(error))?
            },
            other => other.map_err(|error| self.call_error(error))?,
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
