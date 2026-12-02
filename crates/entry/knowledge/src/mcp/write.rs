//! The writing tools: `knowledge_create`, `knowledge_update`,
//! `knowledge_move` and `knowledge_trash`.
//!
//! `knowledge_update` names the revision it was read at and is refused with
//! `revision_conflict` when the variant moved on, so an agent reads again
//! before it writes over someone else's edit.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use systemprompt_extension::mcp::McpToolHandler;
use systemprompt_identifiers::McpExecutionId;
use systemprompt_models::execution::context::RequestContext;
use systemprompt_models::knowledge::KnowledgeDocumentMove;
use systemprompt_models::knowledge::exchange::KnowledgeSave;

use super::KnowledgeMcpTools;
use super::io::{
    CreateInput, DocumentInput, DocumentOutput, MoveInput, ReadOutput, UpdateInput, VariantOutput,
};
use super::support::{caller, tool_error};
use crate::backend::KnowledgeFailure;

macro_rules! write_tool {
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

write_tool!(
    CreateHandler,
    "knowledge_create",
    "Create a knowledge document with its first language. Search first, to avoid duplicates.",
    CreateInput,
    ReadOutput,
    |backend, who, input| async {
        input.0.variant.check().map_err(KnowledgeFailure::from)?;
        backend.create_document(&who, &input.0).await
    }
);

write_tool!(
    UpdateHandler,
    "knowledge_update",
    "Replace one language of a knowledge document, from the revision you read.",
    UpdateInput,
    VariantOutput,
    |backend, who, input| async {
        input.variant.check().map_err(KnowledgeFailure::from)?;
        let save = KnowledgeSave {
            expected_revision: input.expected_revision,
            variant: input.variant,
        };
        backend
            .save_variant(&who, &input.document_id, &input.lang, &save)
            .await
    }
);

write_tool!(
    MoveHandler,
    "knowledge_move",
    "Move a knowledge document under another parent of its space, or to the top level.",
    MoveInput,
    DocumentOutput,
    |backend, who, input| {
        let to = KnowledgeDocumentMove {
            parent: input.parent_id,
            position: input.position,
        };
        async move { backend.move_document(&who, &input.document_id, &to).await }
    }
);

write_tool!(
    TrashHandler,
    "knowledge_trash",
    "Move a knowledge document to the trash; it can be restored.",
    DocumentInput,
    DocumentOutput,
    |backend, who, input| backend.trash_document(&who, &input.document_id)
);
