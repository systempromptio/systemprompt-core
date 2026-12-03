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

mod catalog;
mod catalog_io;
mod files;
mod io;
pub mod links;
mod read;
mod support;
#[cfg(feature = "server")]
pub mod toolset;
mod write;

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolRequestParams, CallToolResult, ContentBlock, ErrorCode, Tool};
use systemprompt_extension::mcp::{McpToolHandler, ToolExecution, VerifiedCaller, execute};
use systemprompt_identifiers::McpServerId;
use systemprompt_models::mcp::ClientProfile;

pub use catalog::{
    CreateTreeHandler, CreateTreeInput, CreateTreeOutput, ExportHandler, ExportInput, ExportOutput,
    MetadataHandler, MetadataInput, MetadataOutput, MetadataSchemaHandler, MetadataSchemaOutput,
    SpaceInput, TreeNodeInput,
};
pub use files::{
    AssetLinkHandler, AssetLinkInput, AssetLinkOutput, AssetUploadHandler, AssetUploadInput,
    AssetUploadOutput, RequestUploadHandler, RequestUploadInput, RequestUploadOutput,
};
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
use links::KnowledgeLinks;

pub const INSTRUCTIONS: &str = "The knowledge base: spaces holding trees of documents, each \
    in one or more languages. Every call runs as the connected person and honours their \
    access: what they may not read does not exist for them. Reading: `knowledge_search` \
    for passages, `knowledge_answer` for a cited answer, `knowledge_tree` to navigate and \
    `knowledge_read` for a whole document. Writing: `knowledge_create`, \
    `knowledge_update` (from the revision you read), `knowledge_move` and \
    `knowledge_trash`; `knowledge_create_tree` for a whole outline. Metadata: \
    `knowledge_metadata` and `knowledge_metadata_schema`; `knowledge_export` for every \
    language. Files: `knowledge_assets`, `knowledge_asset_upload`, `knowledge_asset_link` \
    and `knowledge_request_upload`. Search before creating, to avoid duplicates.";

pub const TOOL_NAMES: [&str; 17] = [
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
    "knowledge_create_tree",
    "knowledge_export",
    "knowledge_metadata",
    "knowledge_metadata_schema",
    "knowledge_asset_upload",
    "knowledge_asset_link",
    "knowledge_request_upload",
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
    links: Option<KnowledgeLinks>,
}

impl KnowledgeMcpTools {
    #[must_use]
    pub const fn new(backend: DynKnowledgeBackend, server_name: McpServerId) -> Self {
        Self {
            backend,
            server_name,
            links: None,
        }
    }

    #[must_use]
    pub fn with_links(mut self, links: KnowledgeLinks) -> Self {
        self.links = Some(links);
        self
    }

    #[must_use]
    pub const fn links(&self) -> Option<&KnowledgeLinks> {
        self.links.as_ref()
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
            CreateTreeHandler { tools: self }.tool_definition(name),
            ExportHandler { tools: self }.tool_definition(name),
            MetadataHandler { tools: self }.tool_definition(name),
            MetadataSchemaHandler { tools: self }.tool_definition(name),
            AssetUploadHandler { tools: self }.tool_definition(name),
            AssetLinkHandler { tools: self }.tool_definition(name),
            RequestUploadHandler { tools: self }.tool_definition(name),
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
            "knowledge_create_tree" => run(call, &CreateTreeHandler { tools: self }).await,
            "knowledge_export" => run(call, &ExportHandler { tools: self }).await,
            "knowledge_metadata" => run(call, &MetadataHandler { tools: self }).await,
            "knowledge_metadata_schema" => run(call, &MetadataSchemaHandler { tools: self }).await,
            "knowledge_asset_upload" => run(call, &AssetUploadHandler { tools: self }).await,
            "knowledge_asset_link" => run(call, &AssetLinkHandler { tools: self }).await,
            "knowledge_request_upload" => run(call, &RequestUploadHandler { tools: self }).await,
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
