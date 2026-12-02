//! The inputs and outputs of the knowledge tools.
//!
//! Inputs are typed structs whose JSON Schema is derived; outputs wrap the
//! wire types of `systemprompt_models::knowledge` transparently, so a tool
//! answers exactly what the matching route answers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_extension::mcp::McpOutputSchema;
use systemprompt_identifiers::KnowledgeDocumentId;
use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeAssetList, KnowledgeCreate, KnowledgeDocumentRead,
    KnowledgeSearchResults, KnowledgeTarget, KnowledgeTree,
};
use systemprompt_models::knowledge::{
    KnowledgeAccessPanel, KnowledgeDocument, KnowledgeVariant, KnowledgeVariantWrite,
};

/// The tree in a language; the space's default one when absent.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct TreeInput {
    #[serde(default)]
    pub lang: Option<String>,
}

/// One document to read, in a language.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ReadInput {
    pub document_id: KnowledgeDocumentId,
    #[serde(default)]
    pub lang: Option<String>,
}

/// A document to create, with its first variant.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct CreateInput(pub KnowledgeCreate);

/// A write of one variant, from the revision it was read at.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct UpdateInput {
    pub document_id: KnowledgeDocumentId,
    pub lang: String,
    #[serde(default)]
    pub expected_revision: Option<i32>,
    pub variant: KnowledgeVariantWrite,
}

/// Where a document moves inside its space.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct MoveInput {
    pub document_id: KnowledgeDocumentId,
    #[serde(default)]
    pub parent_id: Option<KnowledgeDocumentId>,
    #[serde(default)]
    pub position: Option<i32>,
}

/// One document by id.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct DocumentInput {
    pub document_id: KnowledgeDocumentId,
}

/// The space or document whose access to read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct AccessInput {
    pub target: KnowledgeTarget,
}

macro_rules! knowledge_output {
    ($name:ident, $inner:ty, $artifact:literal) => {
        #[doc = concat!("The `", $artifact, "` tool's reply.")]
        #[derive(Debug, Clone, Serialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(pub $inner);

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

knowledge_output!(TreeOutput, KnowledgeTree, "knowledge_tree");
knowledge_output!(ReadOutput, KnowledgeDocumentRead, "knowledge_read");
knowledge_output!(SearchOutput, KnowledgeSearchResults, "knowledge_search");
knowledge_output!(AnswerOutput, KnowledgeAnswer, "knowledge_answer");
knowledge_output!(VariantOutput, KnowledgeVariant, "knowledge_update");
knowledge_output!(DocumentOutput, KnowledgeDocument, "knowledge_document");
knowledge_output!(AssetsOutput, KnowledgeAssetList, "knowledge_assets");
knowledge_output!(AccessOutput, KnowledgeAccessPanel, "knowledge_access");
