//! Wire shaping of a persisted artifact for the negotiated client profile.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::model::{CallToolResult, ContentBlock, MetaObject, ResourceContents};
use serde_json::Value as JsonValue;
use systemprompt_extension::mcp::{MODEL_TEXT_BUDGET, body_text, fit_result, model_text};
use systemprompt_identifiers::{ArtifactId, McpExecutionId, McpServerId};
use systemprompt_models::RequestContext;
use systemprompt_models::artifacts::{EXECUTION_META_KEY, ExecutionMetadata};
use systemprompt_models::mcp::{ClientProfile, McpResourceUiMeta};
use systemprompt_models::sessions::{REFERENCES_META_KEY, SessionReference};

use super::UI_RESOURCE_URI_META_KEY;
use crate::services::ui_renderer::{
    RenderTarget, UiRendererRegistry, UiResource, artifact_resource_uri, artifact_ui_resource,
};

pub(super) struct RenderedArtifact {
    pub(super) artifact_id: ArtifactId,
    pub(super) mcp_execution_id: McpExecutionId,
    pub(super) server_name: McpServerId,
    pub(super) artifact_type: String,
    pub(super) title: Option<String>,
    // JSON: the stored (scanned, redacted) artifact body.
    pub(super) payload: JsonValue,
}

pub(super) struct WireShape<'a> {
    pub(super) client: &'a ClientProfile,
    pub(super) summary: String,
    pub(super) text_body: Option<String>,
    pub(super) terse: bool,
    pub(super) model_text_budget: usize,
    // JSON: MCP `structuredContent` — schema-less per the spec.
    pub(super) structured_output: JsonValue,
    pub(super) metadata: &'a ExecutionMetadata,
    pub(super) references: Vec<SessionReference>,
}

impl WireShape<'_> {
    pub(super) fn into_result(
        self,
        artifact: &RenderedArtifact,
        ctx: &RequestContext,
        renderers: &UiRendererRegistry,
    ) -> CallToolResult {
        let include_ui = self.client.supports_ui();
        let include_structured = self.client.supports_structured_content();
        let uri = artifact_resource_uri(&artifact.server_name, &artifact.artifact_id);

        let (text, structured) = if include_structured {
            let (text, structured) = self.fitted(include_ui);
            (text, Some(structured))
        } else {
            (self.unstructured_text(), None)
        };
        let mut content = vec![ContentBlock::text(text)];
        if include_ui && let Some(block) = ui_resource_block(artifact, ctx, renderers, &uri) {
            content.push(block);
        }

        let mut result = CallToolResult::success(content);
        if let Some(structured) = structured {
            result.structured_content = Some(structured);
        }
        if self.terse {
            let mut meta = terse_execution_meta(&artifact.artifact_id, &artifact.mcp_execution_id);
            if include_ui {
                meta.0
                    .insert(UI_RESOURCE_URI_META_KEY.to_owned(), JsonValue::String(uri));
            }
            result = result.with_meta(Some(meta));
        } else if include_ui || include_structured {
            result = result.with_meta(wire_meta(
                self.metadata,
                &artifact.artifact_id,
                &artifact.mcp_execution_id,
                &uri,
            ));
        }
        with_references(result, &self.references)
    }

    // JSON: the text block and the `structuredContent` for a client that
    // takes structured content. The text is always held to its half of the
    // budget. The structured content is data a program may read, so it is
    // trimmed to the other half only for a tool that set a budget of its
    // own; under the default budget, and beside an embedded UI, it is whole.
    fn fitted(&self, include_ui: bool) -> (String, JsonValue) {
        if include_ui {
            return (self.summary.clone(), self.structured_output.clone());
        }
        let body = if self.terse {
            None
        } else {
            self.text_body.as_deref()
        };
        let fitted = fit_result(
            &self.summary,
            &self.structured_output,
            body,
            self.model_text_budget,
        );
        if self.model_text_budget == MODEL_TEXT_BUDGET {
            return (fitted.text, self.structured_output.clone());
        }
        (fitted.text, fitted.structured)
    }

    fn unstructured_text(&self) -> String {
        let summary = &self.summary;
        // Why: MCP 2025-06-18 says structuredContent SHOULD be mirrored as serialised
        // JSON in a text block; a client that takes no structured content reads
        // the data only here, so it gets the whole budget.
        if self.terse {
            return model_text(summary, &self.structured_output, self.model_text_budget);
        }
        if let Some(body) = &self.text_body {
            return body_text(summary, body, self.model_text_budget);
        }
        let pretty = serde_json::to_string_pretty(&self.structured_output)
            .unwrap_or_else(|_| self.structured_output.to_string());
        format!("{summary}\n\n```json\n{pretty}\n```")
    }
}

// Why: every client gets the declared references, whatever else its profile
// takes, so the session records them however the result reached the wire.
fn with_references(mut result: CallToolResult, references: &[SessionReference]) -> CallToolResult {
    if references.is_empty() {
        return result;
    }
    let Ok(declared) = serde_json::to_value(references) else {
        return result;
    };
    let mut meta = result.meta.take().unwrap_or_default();
    meta.0.insert(REFERENCES_META_KEY.to_owned(), declared);
    result.meta = Some(meta);
    result
}

#[must_use]
pub fn terse_execution_meta(artifact_id: &ArtifactId, exec_id: &McpExecutionId) -> MetaObject {
    let mut fields = serde_json::Map::new();
    fields.insert(
        "artifact_id".to_owned(),
        JsonValue::String(artifact_id.to_string()),
    );
    fields.insert(
        "mcp_execution_id".to_owned(),
        JsonValue::String(exec_id.to_string()),
    );
    let mut meta = serde_json::Map::new();
    meta.insert(EXECUTION_META_KEY.to_owned(), JsonValue::Object(fields));
    MetaObject(meta)
}

fn wire_meta(
    metadata: &ExecutionMetadata,
    artifact_id: &ArtifactId,
    exec_id: &McpExecutionId,
    ui_resource_uri: &str,
) -> Option<MetaObject> {
    let mut fields = metadata.to_object().ok()?;
    fields.insert(
        "artifact_id".to_owned(),
        JsonValue::String(artifact_id.to_string()),
    );
    fields.insert(
        "mcp_execution_id".to_owned(),
        JsonValue::String(exec_id.to_string()),
    );

    let mut meta = serde_json::Map::new();
    meta.insert(EXECUTION_META_KEY.to_owned(), JsonValue::Object(fields));
    meta.insert(
        UI_RESOURCE_URI_META_KEY.to_owned(),
        JsonValue::String(ui_resource_uri.to_owned()),
    );
    Some(MetaObject(meta))
}

fn ui_resource_block(
    artifact: &RenderedArtifact,
    ctx: &RequestContext,
    renderers: &UiRendererRegistry,
    uri: &str,
) -> Option<ContentBlock> {
    let target = RenderTarget {
        artifact_id: &artifact.artifact_id,
        artifact_type: &artifact.artifact_type,
        payload: &artifact.payload,
        context_id: ctx.context_id().clone(),
        title: artifact.title.clone(),
    };

    let resource = match artifact_ui_resource(renderers, &target) {
        Ok(resource) => resource,
        Err(e) => {
            tracing::warn!(
                error = %e,
                artifact_id = %artifact.artifact_id,
                artifact_type = %artifact.artifact_type,
                "Artifact UI rendering failed; returning result without embedded resource"
            );
            return None;
        },
    };

    let ui_meta = McpResourceUiMeta::new()
        .with_prefers_border(true)
        .with_csp_opt(Some(resource.csp.to_mcp_domains()));

    Some(ContentBlock::resource(
        ResourceContents::TextResourceContents {
            uri: uri.to_owned(),
            mime_type: Some(UiResource::mime_type().to_owned()),
            text: resource.html,
            meta: Some(MetaObject(ui_meta.to_meta_map())),
        },
    ))
}
