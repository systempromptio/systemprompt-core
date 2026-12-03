//! The `knowledge` toolset this crate contributes to the MCP host's
//! `ToolsetSlot`.
//!
//! A hosted server that lists `knowledge` serves [`KnowledgeMcpTools`] over the
//! backend the `knowledge-http` member provides, with signed links when the
//! member's seams hold a link key. Without a backend in the host state the
//! toolset offers no tools, so a server that lists it still boots.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Tool};
use systemprompt_extension::mcp::{McpToolset, ToolsetCall};
use systemprompt_identifiers::McpServerId;
use systemprompt_mcp_host::HostContext;
use systemprompt_mcp_host::contract::ToolsetSlotBuilder;
use systemprompt_mcp_host::toolsets::ToolsetBuildResult;

use super::{INSTRUCTIONS, KnowledgeMcpTools, KnowledgeToolCall};
use crate::backend::DynKnowledgeBackend;
use crate::job::KnowledgeSeams;

pub const KNOWLEDGE_TOOLSET: &str = "knowledge";

#[derive(Debug)]
struct KnowledgeToolset(KnowledgeMcpTools);

#[async_trait]
impl McpToolset for KnowledgeToolset {
    fn id(&self) -> &str {
        KNOWLEDGE_TOOLSET
    }

    fn instructions(&self) -> &'static str {
        INSTRUCTIONS
    }

    fn tools(&self) -> Vec<Tool> {
        self.0.list_tools()
    }

    async fn call(&self, call: ToolsetCall<'_>) -> Result<CallToolResult, McpError> {
        Box::pin(self.0.call(KnowledgeToolCall {
            executor: call.executor,
            request: call.request,
            caller: call.caller,
            client: call.client,
        }))
        .await
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the ToolsetBuildFn pointer"
)]
fn build(host: &HostContext, server: &McpServerId) -> ToolsetBuildResult {
    let state = host.state();
    let Some(backend) = state.find::<DynKnowledgeBackend>() else {
        return Ok(None);
    };
    let mut tools = KnowledgeMcpTools::new(Arc::clone(backend), server.clone());
    if let Some(links) = state
        .find::<KnowledgeSeams>()
        .and_then(KnowledgeSeams::links)
    {
        tools = tools.with_links(links.clone());
    }
    Ok(Some(Box::new(KnowledgeToolset(tools))))
}

pub fn contribute(slot: &mut ToolsetSlotBuilder) {
    slot.toolset(KNOWLEDGE_TOOLSET, build);
}
