//! The knowledge base's MCP tools.
//!
//! [`KnowledgeMcpTools`] is what an MCP server composes:
//! [`KnowledgeMcpTools::list_tools`] for `tools/list` and
//! [`KnowledgeMcpTools::call`] to run one tool through core's tool execution
//! after the server authenticated the request. Every tool acts as the
//! authenticated user on the request context and calls the same
//! [`crate::backend::KnowledgeBackend`] operation as the matching route, so
//! a tool sees and may change exactly what that person may. Inputs and
//! outputs are typed; their schemas are derived. A refusal comes back as a
//! tool result with `isError: true` and the refusal's message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod io;
mod read;
mod support;
mod write;

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolRequestParams, CallToolResult, ContentBlock, ErrorCode, Tool};
use systemprompt_extension::mcp::{McpToolHandler, ToolExecution, VerifiedCaller, execute};
use systemprompt_identifiers::McpServerId;
use systemprompt_models::mcp::ClientProfile;

pub use io::{
    AccessInput, AccessOutput, AnswerOutput, AssetsOutput, CreateInput, DocumentInput,
    DocumentOutput, MoveInput, ReadInput, ReadOutput, SearchOutput, TreeInput, TreeOutput,
    UpdateInput, VariantOutput,
};
pub use read::{
    AccessHandler, AnswerHandler, AssetsHandler, ReadHandler, SearchHandler, TreeHandler,
};
pub use write::{CreateHandler, MoveHandler, TrashHandler, UpdateHandler};

use crate::backend::DynKnowledgeBackend;

pub const INSTRUCTIONS: &str = "The knowledge base: spaces holding trees of documents, each \
    in one or more languages. Every call runs as the connected person and honours their \
    access: what they may not read does not exist for them. Reading: `knowledge_search` \
    for passages, `knowledge_answer` for a cited answer, `knowledge_tree` to navigate and \
    `knowledge_read` for a whole document. Writing: `knowledge_create`, \
    `knowledge_update` (from the revision you read), `knowledge_move` and \
    `knowledge_trash`. Search before creating, to avoid duplicates.";

pub const TOOL_NAMES: [&str; 10] = [
    "knowledge_tree",
    "knowledge_read",
    "knowledge_search",
    "knowledge_answer",
    "knowledge_assets",
    "knowledge_access",
    "knowledge_create",
    "knowledge_update",
    "knowledge_move",
    "knowledge_trash",
];

/// One tool call, already authenticated by the composing server.
#[derive(Debug, Clone, Copy)]
pub struct KnowledgeToolCall<'a> {
    pub executor: &'a dyn ToolExecution,
    pub request: &'a CallToolRequestParams,
    pub caller: &'a VerifiedCaller,
    pub client: &'a ClientProfile,
}

/// The knowledge tools of one MCP server.
#[derive(Debug, Clone)]
pub struct KnowledgeMcpTools {
    backend: DynKnowledgeBackend,
    server_name: McpServerId,
}

impl KnowledgeMcpTools {
    #[must_use]
    pub const fn new(backend: DynKnowledgeBackend, server_name: McpServerId) -> Self {
        Self {
            backend,
            server_name,
        }
    }

    #[must_use]
    pub const fn backend(&self) -> &DynKnowledgeBackend {
        &self.backend
    }

    #[must_use]
    pub fn list_tools(&self) -> Vec<Tool> {
        let name = &self.server_name;
        vec![
            TreeHandler { tools: self }.tool_definition(name),
            ReadHandler { tools: self }.tool_definition(name),
            SearchHandler { tools: self }.tool_definition(name),
            AnswerHandler { tools: self }.tool_definition(name),
            AssetsHandler { tools: self }.tool_definition(name),
            AccessHandler { tools: self }.tool_definition(name),
            CreateHandler { tools: self }.tool_definition(name),
            UpdateHandler { tools: self }.tool_definition(name),
            MoveHandler { tools: self }.tool_definition(name),
            TrashHandler { tools: self }.tool_definition(name),
        ]
    }

    pub async fn call(&self, call: KnowledgeToolCall<'_>) -> Result<CallToolResult, McpError> {
        let outcome = match call.request.name.as_ref() {
            "knowledge_tree" => run(call, &TreeHandler { tools: self }).await,
            "knowledge_read" => run(call, &ReadHandler { tools: self }).await,
            "knowledge_search" => run(call, &SearchHandler { tools: self }).await,
            "knowledge_answer" => run(call, &AnswerHandler { tools: self }).await,
            "knowledge_assets" => run(call, &AssetsHandler { tools: self }).await,
            "knowledge_access" => run(call, &AccessHandler { tools: self }).await,
            "knowledge_create" => run(call, &CreateHandler { tools: self }).await,
            "knowledge_update" => run(call, &UpdateHandler { tools: self }).await,
            "knowledge_move" => run(call, &MoveHandler { tools: self }).await,
            "knowledge_trash" => run(call, &TrashHandler { tools: self }).await,
            other => Err(McpError::invalid_params(
                format!(
                    "Unknown tool: '{other}'. This server exposes: {}.",
                    TOOL_NAMES.join(", ")
                ),
                None,
            )),
        };
        match outcome {
            Err(error) if error.code == ErrorCode::INVALID_PARAMS => Ok(CallToolResult::error(
                vec![ContentBlock::text(error.message.to_string())],
            )),
            other => other,
        }
    }
}

async fn run<H: McpToolHandler>(
    call: KnowledgeToolCall<'_>,
    handler: &H,
) -> Result<CallToolResult, McpError> {
    Box::pin(execute(
        call.executor,
        handler,
        call.request,
        call.caller,
        call.client,
    ))
    .await
}
