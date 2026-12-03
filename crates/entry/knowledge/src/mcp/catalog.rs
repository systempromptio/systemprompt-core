//! The catalogue tools: `knowledge_create_tree`, `knowledge_export`,
//! `knowledge_metadata` and `knowledge_metadata_schema`.
//!
//! Each composes the backend operations the routes call, so it honours the
//! caller's access exactly as they do: a tree is created one document at a
//! time, parents first, and an export reads every language the caller may.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use systemprompt_extension::mcp::{McpOutputSchema, McpToolHandler};
use systemprompt_identifiers::{KnowledgeDocumentId, McpExecutionId};
use systemprompt_models::execution::context::RequestContext;
use systemprompt_models::knowledge::exchange::KnowledgeCreate;
use systemprompt_models::knowledge::{
    KnowledgeFrontMatter, KnowledgeVariantWrite, NewKnowledgeDocument, PropertyValues, RagMode,
};

use super::KnowledgeMcpTools;
pub use super::catalog_io::{
    CreateTreeInput, CreateTreeOutput, ExportInput, ExportOutput, MetadataInput, MetadataOutput,
    MetadataSchemaOutput, SpaceInput, TreeNodeInput,
};
use super::support::{caller, tool_error};
use crate::backend::{KnowledgeFailure, KnowledgeRequestCaller};

macro_rules! catalog_tool {
    ($handler:ident, $name:literal, $about:literal, $read_only:literal, $input:ty, $output:ty, $run:path) => {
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
                $read_only
            }

            async fn handle(
                &self,
                input: $input,
                ctx: &RequestContext,
                _exec_id: &McpExecutionId,
            ) -> Result<($output, String), McpError> {
                let who = caller(ctx)?;
                let reply = $run(self.tools, &who, input).await?;
                Ok((reply, $name.to_owned()))
            }
        }
    };
}

macro_rules! catalog_output {
    ($name:ident, $artifact:literal) => {
        impl McpOutputSchema for $name {
            fn artifact_type() -> &'static str {
                $artifact
            }

            fn terse_wire(&self) -> bool {
                true
            }
        }
    };
}

catalog_output!(CreateTreeOutput, "knowledge_create_tree");
catalog_output!(ExportOutput, "knowledge_export");
catalog_output!(MetadataOutput, "knowledge_metadata");
catalog_output!(MetadataSchemaOutput, "knowledge_metadata_schema");

catalog_tool!(
    CreateTreeHandler,
    "knowledge_create_tree",
    "Create a tree of knowledge documents in one language, parents before children.",
    false,
    CreateTreeInput,
    CreateTreeOutput,
    create_tree
);

catalog_tool!(
    ExportHandler,
    "knowledge_export",
    "Export a knowledge document with every language variant you may read.",
    true,
    ExportInput,
    ExportOutput,
    export
);

catalog_tool!(
    MetadataHandler,
    "knowledge_metadata",
    "Read a knowledge document's front matter and typed properties in a language.",
    true,
    MetadataInput,
    MetadataOutput,
    metadata
);

catalog_tool!(
    MetadataSchemaHandler,
    "knowledge_metadata_schema",
    "Read the typed properties a knowledge space's documents carry, and its languages.",
    true,
    SpaceInput,
    MetadataSchemaOutput,
    metadata_schema
);

async fn create_tree(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: CreateTreeInput,
) -> Result<CreateTreeOutput, McpError> {
    let mut created = Vec::new();
    let mut pending: Vec<(Option<KnowledgeDocumentId>, TreeNodeInput)> = input
        .nodes
        .into_iter()
        .rev()
        .map(|node| (input.parent.clone(), node))
        .collect();
    while let Some((parent, node)) = pending.pop() {
        let create = KnowledgeCreate {
            document: NewKnowledgeDocument {
                space: input.space.clone(),
                parent,
                position: None,
                slug: node.slug,
                icon: node.icon,
                rag_mode: RagMode::Default,
            },
            lang: input.lang.clone(),
            variant: KnowledgeVariantWrite {
                title: node.title,
                description: node.description,
                body: node.body,
                front_matter: KnowledgeFrontMatter::new(),
                properties: PropertyValues::new(),
            },
        };
        let read = tools
            .backend()
            .create_document(who, &create)
            .await
            .map_err(tool_error)?;
        let id = read.document.id.clone();
        pending.extend(
            node.children
                .into_iter()
                .rev()
                .map(|child| (Some(id.clone()), child)),
        );
        created.push(read.document);
    }
    Ok(CreateTreeOutput { created })
}

async fn export(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: ExportInput,
) -> Result<ExportOutput, McpError> {
    let backend = tools.backend();
    let summaries = backend
        .list_variants(who, &input.document_id)
        .await
        .map_err(tool_error)?;
    let mut document = None;
    let mut variants = Vec::with_capacity(summaries.len());
    for summary in summaries {
        let read = backend
            .read_document(who, &input.document_id, Some(summary.lang.as_str()))
            .await
            .map_err(tool_error)?;
        document = Some(read.document);
        variants.push(read.variant);
    }
    let document = document.ok_or_else(|| tool_error(KnowledgeFailure::NotFound))?;
    Ok(ExportOutput { document, variants })
}

async fn metadata(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: MetadataInput,
) -> Result<MetadataOutput, McpError> {
    let read = tools
        .backend()
        .read_document(who, &input.document_id, input.lang.as_deref())
        .await
        .map_err(tool_error)?;
    Ok(MetadataOutput {
        document: read.document,
        lang: read.variant.lang,
        front_matter: read.variant.front_matter,
        properties: read.variant.properties,
    })
}

async fn metadata_schema(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: SpaceInput,
) -> Result<MetadataSchemaOutput, McpError> {
    let tree = tools.backend().tree(who, None).await.map_err(tool_error)?;
    let space = tree
        .spaces
        .into_iter()
        .map(|entry| entry.space)
        .find(|space| space.id == input.space_id)
        .ok_or_else(|| tool_error(KnowledgeFailure::NotFound))?;
    Ok(MetadataSchemaOutput {
        space: space.id,
        default_lang: space.default_lang,
        langs: space.langs,
        properties: space.properties,
    })
}
