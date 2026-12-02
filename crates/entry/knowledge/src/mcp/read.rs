//! The reading tools: `knowledge_tree`, `knowledge_read`,
//! `knowledge_search`, `knowledge_answer`, `knowledge_assets` and
//! `knowledge_access`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use systemprompt_extension::mcp::McpToolHandler;
use systemprompt_identifiers::McpExecutionId;
use systemprompt_models::execution::context::RequestContext;
use systemprompt_models::knowledge::exchange::{KnowledgeQuestion, KnowledgeSearchQuery};

use super::KnowledgeMcpTools;
use super::io::{
    AccessInput, AccessOutput, AnswerOutput, AssetsOutput, DocumentInput, ReadInput, ReadOutput,
    SearchOutput, TreeInput, TreeOutput,
};
use super::support::{caller, tool_error};

macro_rules! read_tool {
    ($handler:ident, $name:literal, $about:literal, $input:ty, $output:ident, |$tools:ident, $who:ident, $arg:ident| $body:expr) => {
        #[doc = concat!("The `", $name, "` tool.")]
        #[derive(Debug, Clone, Copy)]
        pub struct $handler<'a> {
            pub tools: &'a KnowledgeMcpTools,
        }

        impl McpToolHandler for $handler<'_> {
            type Input = $input;
            type Output = $output;

            fn tool_name(&self) -> &'static str {
                $name
            }

            fn description(&self) -> &'static str {
                $about
            }

            fn read_only(&self) -> bool {
                true
            }

            async fn handle(
                &self,
                $arg: $input,
                ctx: &RequestContext,
                _exec_id: &McpExecutionId,
            ) -> Result<($output, String), McpError> {
                let $who = caller(ctx)?;
                let $tools = self.tools.backend();
                let reply = $body.await.map_err(tool_error)?;
                Ok(($output(reply), $name.to_owned()))
            }
        }
    };
}

read_tool!(
    TreeHandler,
    "knowledge_tree",
    "List the knowledge spaces and the documents you may read in each, as a tree.",
    TreeInput,
    TreeOutput,
    |backend, who, input| backend.tree(&who, input.lang.as_deref())
);

read_tool!(
    ReadHandler,
    "knowledge_read",
    "Read one knowledge document in a language, with its other languages.",
    ReadInput,
    ReadOutput,
    |backend, who, input| backend.read_document(&who, &input.document_id, input.lang.as_deref())
);

read_tool!(
    SearchHandler,
    "knowledge_search",
    "Search the knowledge base: semantic and keyword passages you may read, best first.",
    KnowledgeSearchQuery,
    SearchOutput,
    |backend, who, input| backend.search(&who, &input)
);

read_tool!(
    AnswerHandler,
    "knowledge_answer",
    "Answer a question from the knowledge base, citing the passages it used.",
    KnowledgeQuestion,
    AnswerOutput,
    |backend, who, input| backend.answer(&who, &input)
);

read_tool!(
    AssetsHandler,
    "knowledge_assets",
    "List the files attached to a knowledge document.",
    DocumentInput,
    AssetsOutput,
    |backend, who, input| backend.list_assets(&who, &input.document_id)
);

read_tool!(
    AccessHandler,
    "knowledge_access",
    "Show who may read, write or manage a knowledge space or document.",
    AccessInput,
    AccessOutput,
    |backend, who, input| backend.access(&who, &input.target)
);
