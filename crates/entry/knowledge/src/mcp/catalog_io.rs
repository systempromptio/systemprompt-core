//! The inputs and outputs of the catalogue tools.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_models::knowledge::{
    KnowledgeDocument, KnowledgeFrontMatter, KnowledgeVariant, PropertySchema, PropertyValues,
};

/// One document of a tree to create, with its children.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct TreeNodeInput {
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub children: Vec<Self>,
}

/// A tree of documents to create in one language, under a parent or at the top.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct CreateTreeInput {
    pub space: KnowledgeSpaceId,
    #[serde(default)]
    pub parent: Option<KnowledgeDocumentId>,
    pub lang: String,
    pub nodes: Vec<TreeNodeInput>,
}

/// The documents a tree created, parents before their children.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CreateTreeOutput {
    pub created: Vec<KnowledgeDocument>,
}

/// One document whose every language to export.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ExportInput {
    pub document_id: KnowledgeDocumentId,
}

/// A document and every variant the caller may read.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ExportOutput {
    pub document: KnowledgeDocument,
    pub variants: Vec<KnowledgeVariant>,
}

/// One document's metadata in a language.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct MetadataInput {
    pub document_id: KnowledgeDocumentId,
    #[serde(default)]
    pub lang: Option<String>,
}

/// A variant's front matter and typed properties.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct MetadataOutput {
    pub document: KnowledgeDocument,
    pub lang: String,
    pub front_matter: KnowledgeFrontMatter,
    pub properties: PropertyValues,
}

/// The space whose property schema to read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct SpaceInput {
    pub space_id: KnowledgeSpaceId,
}

/// The properties a space's variants carry, and its languages.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct MetadataSchemaOutput {
    pub space: KnowledgeSpaceId,
    pub default_lang: String,
    pub langs: Vec<String>,
    pub properties: PropertySchema,
}
