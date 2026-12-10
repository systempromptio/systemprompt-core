//! Client-aware MCP tool-response assembly.
//!
//! Every tool output is persisted as an artifact through the ingestion
//! narrow waist ([`ArtifactIngest`]) — the same path a proxied,
//! gateway-replayed or hook-reported result takes, so in-process output is
//! scanned, content- addressed and linked exactly like everything else — then
//! shaped for the wire according to the negotiated [`ClientProfile`]:
//!
//! - Hosts that negotiated the MCP Apps UI extension receive the embedded
//!   `ui://` resource and [`UI_RESOURCE_URI_META_KEY`] alongside the text
//!   summary.
//! - Clients on protocol `2025-06-18` or later receive `structuredContent`
//!   holding the tool's typed output directly, matching the advertised output
//!   schema.
//! - Everything else — including clients whose declaration is unknown —
//!   receives only text content, with the artifact body folded into the text
//!   block so the data still arrives.
//!
//! Execution provenance travels under the single reverse-DNS `_meta` key
//! [`EXECUTION_META_KEY`](systemprompt_models::artifacts::EXECUTION_META_KEY);
//! MCP reserves unprefixed `_meta` keys, so no bare field ever reaches the
//! wire. An output that opts into the terse wire
//! ([`McpOutputSchema::terse_wire`](crate::McpOutputSchema::terse_wire))
//! carries only what a client correlates on: the artifact id and the MCP
//! execution id ([`terse_execution_meta`]); every other output carries the
//! full execution provenance. Rendering is presentational: a renderer failure
//! drops the embedded resource rather than failing the tool call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod wire;

use crate::services::artifact_ingest::ArtifactIngest;
use crate::services::ui_renderer::UiRendererRegistry;
use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, ContentBlock};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value as JsonValue;
use systemprompt_extension::mcp::McpOutputSchema;
use systemprompt_extension::mcp::artifacts::{IngestOutcome, IngestRequest};
use systemprompt_identifiers::{McpExecutionId, McpServerId, McpToolName};
use systemprompt_models::RequestContext;
use systemprompt_models::artifacts::ExecutionMetadata;
use systemprompt_models::mcp::{ClientProfile, ExecutionSource};

pub use wire::terse_execution_meta;
use wire::{RenderedArtifact, WireShape};

pub const UI_RESOURCE_URI_META_KEY: &str = "io.systemprompt/ui-resource-uri";

#[derive(Clone, Debug)]
pub struct ToolIdentity {
    server_name: McpServerId,
    tool_name: McpToolName,
}

impl ToolIdentity {
    pub const fn new(server_name: McpServerId, tool_name: McpToolName) -> Self {
        Self {
            server_name,
            tool_name,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ResponseServices<'a> {
    pub ingest: &'a ArtifactIngest,
    pub renderers: &'a UiRendererRegistry,
}

pub struct McpResponseBuilder<T: Serialize + JsonSchema> {
    output: T,
    identity: ToolIdentity,
    ctx: RequestContext,
    mcp_execution_id: McpExecutionId,
    client: ClientProfile,
}

impl<T: Serialize + JsonSchema> std::fmt::Debug for McpResponseBuilder<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpResponseBuilder")
            .field("identity", &self.identity)
            .field("mcp_execution_id", &self.mcp_execution_id)
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

impl<T: Serialize + JsonSchema + McpOutputSchema> McpResponseBuilder<T> {
    pub fn new(
        output: T,
        identity: ToolIdentity,
        ctx: &RequestContext,
        exec_id: &McpExecutionId,
        client: &ClientProfile,
    ) -> Self {
        Self {
            output,
            identity,
            ctx: ctx.clone(),
            mcp_execution_id: exec_id.clone(),
            client: client.clone(),
        }
    }

    pub async fn build(
        self,
        summary: impl Into<String>,
        services: ResponseServices<'_>,
        artifact_type: impl Into<String>,
        title: Option<String>,
    ) -> Result<CallToolResult, McpError> {
        let ResponseServices { ingest, renderers } = services;
        let summary_str = summary.into();
        let artifact_type_str = artifact_type.into();
        let ToolIdentity {
            server_name,
            tool_name,
        } = self.identity;
        let exec_id = self.mcp_execution_id;

        let structured_output = serde_json::to_value(&self.output).map_err(|e| {
            tracing::error!(error = %e, tool = %tool_name, "Failed to serialize tool output");
            McpError::internal_error("Serialization error", None)
        })?;
        let text_body = self.output.text_body();
        let terse = self.output.terse_wire();
        let model_text_budget = self.output.model_text_budget();
        let references = self.output.references();

        let outcome = persist_artifact(
            ingest,
            IngestTarget {
                ctx: &self.ctx,
                tool_name: &tool_name,
                server_name: &server_name,
                exec_id: &exec_id,
            },
            typed_structured(&structured_output, &artifact_type_str),
        )
        .await?;
        let IngestOutcome {
            artifact_id,
            secret_redactions,
            stored_body,
            redacted_body,
            ..
        } = outcome;

        let metadata = ExecutionMetadata::builder(&self.ctx)
            .with_tool(tool_name.clone())
            .with_execution(exec_id.clone())
            .build();

        tracing::info!(artifact_id = %artifact_id, server = %server_name, "Artifact persisted");

        // Why: the embedded UI renders the stored body — the scanned, redacted
        // artifact — while `structuredContent` must stay the typed output the
        // advertised `outputSchema` describes: the ingest may re-shape the
        // body (a `tool_result` envelope around an unrecognised type), and a
        // client that validates the schema rejects that envelope. Only a
        // redaction substitutes the scanned copy, unwrapped back to the typed
        // object, so a secret the scanner removed never reaches the model.
        let redacted = secret_redactions > 0;
        let typed_output = typed_structured(&structured_output, &artifact_type_str);
        let wire_typed = if terse {
            &structured_output
        } else {
            &typed_output
        };
        let wire_output = wire_output(redacted, redacted_body, wire_typed)?;
        let stored_body = if stored_body.is_null() {
            typed_output
        } else {
            stored_body
        };
        let rendered = RenderedArtifact {
            artifact_id,
            mcp_execution_id: exec_id,
            server_name,
            artifact_type: artifact_type_str,
            title,
            payload: stored_body,
        };

        let shape = WireShape {
            client: &self.client,
            summary: summary_str,
            text_body: if redacted { None } else { text_body },
            terse,
            model_text_budget,
            structured_output: wire_output,
            metadata: &metadata,
            references,
        };
        Ok(shape.into_result(&rendered, &self.ctx, renderers))
    }
}

struct IngestTarget<'a> {
    ctx: &'a RequestContext,
    tool_name: &'a McpToolName,
    server_name: &'a McpServerId,
    exec_id: &'a McpExecutionId,
}

async fn persist_artifact(
    ingest: &ArtifactIngest,
    target: IngestTarget<'_>,
    // JSON: the tool's structured content, shaped by each tool's output schema.
    structured: JsonValue,
) -> Result<IngestOutcome, McpError> {
    let mut wire = CallToolResult::success(Vec::new());
    wire.structured_content = Some(structured);
    ingest
        .ingest(IngestRequest {
            result: wire,
            tool_name: target.tool_name.clone(),
            server_name: Some(target.server_name.clone()),
            ai_tool_call_id: target.ctx.ai_tool_call_id().cloned(),
            mcp_execution_id: Some(target.exec_id.clone()),
            ctx: target.ctx.clone(),
            skill: None,
            source: ExecutionSource::InProcess,
            started_at: None,
            input: None,
        })
        .await
        .map_err(|e| {
            tracing::error!(error = %e, tool = %target.tool_name, "Failed to persist artifact");
            McpError::internal_error("Failed to persist artifact", None)
        })
}

/// A body that names its own artifact type, so the ingest stores it as that
/// type rather than as a generic tool result.
// JSON: the typed output object with `x-artifact-type` set when absent.
// JSON: the `structuredContent` sent on the wire — the redacted body when
// the scanner removed a secret, else the typed output.
fn wire_output(
    redacted: bool,
    redacted_body: Option<JsonValue>,
    typed_output: &JsonValue,
) -> Result<JsonValue, McpError> {
    match (redacted, redacted_body) {
        (true, Some(body)) => Ok(unwrap_tool_result(&body)),
        (true, None) => Err(McpError::internal_error(
            "artifact was redacted but the ingest returned no redacted body",
            None,
        )),
        (false, _) => Ok(typed_output.clone()),
    }
}

// JSON: MCP `structuredContent` — schema-less per the spec, tagged with its
// artifact type.
fn typed_structured(output: &JsonValue, artifact_type: &str) -> JsonValue {
    let mut value = output.clone();
    if let Some(map) = value.as_object_mut()
        && !map.contains_key("x-artifact-type")
    {
        map.insert(
            "x-artifact-type".to_owned(),
            JsonValue::String(artifact_type.to_owned()),
        );
    }
    value
}

/// The typed object inside a stored `tool_result` envelope, or the body
/// itself when the ingest stored it as its declared type.
// JSON: the value under `structured_content` of a tool_result body, else the
// input.
fn unwrap_tool_result(stored: &JsonValue) -> JsonValue {
    let is_envelope = stored.get("x-artifact-type").and_then(JsonValue::as_str)
        == Some(systemprompt_models::artifacts::ToolResultArtifact::ARTIFACT_TYPE_STR);
    match stored.get("structured_content") {
        Some(inner) if is_envelope && !inner.is_null() => inner.clone(),
        _ => stored.clone(),
    }
}

impl<T: Serialize + JsonSchema> McpResponseBuilder<T> {
    pub fn build_error(error_message: impl Into<String>) -> CallToolResult {
        let error_text = error_message.into();

        CallToolResult::error(vec![ContentBlock::text(error_text)])
    }
}
