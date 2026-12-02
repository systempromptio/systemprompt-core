//! Knowledge base wire types.
//!
//! The spaces, documents, language variants, revisions, typed properties and
//! access grants of the knowledge base, as the HTTP routes, the MCP tools and
//! the desktop and phone clients exchange them. Nothing here reaches a
//! database: the server half is `systemprompt-knowledge`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod access;
pub mod document;
pub mod exchange;
pub mod input;
pub mod language;
pub mod properties;
pub mod space;
pub mod variant;

pub use access::{
    KnowledgeAccessEntry, KnowledgeAccessPanel, KnowledgeGrant, KnowledgeGrantChange,
    KnowledgeInheritChange, KnowledgeLevel, KnowledgeSubject, KnowledgeSubjectKind,
    KnowledgeSubjectLevel, KnowledgeTreeNode,
};
pub use document::{
    KnowledgeDocument, KnowledgeDocumentMove, NewKnowledgeDocument, RagMode, UnknownRagMode,
};
pub use input::{KnowledgeInputError, is_document_slug, is_space_slug};
pub use language::is_language_code;
pub use properties::{
    PropertyDefinition, PropertyError, PropertyOption, PropertySchema, PropertyType, PropertyValue,
    PropertyValues,
};
pub use space::{KnowledgeSpace, KnowledgeSpaceEdit, NewKnowledgeSpace};
pub use variant::{
    KnowledgeFrontMatter, KnowledgeRevision, KnowledgeVariant, KnowledgeVariantWrite,
};
