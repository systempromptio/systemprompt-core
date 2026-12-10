//! Outputs of the lifecycle tools, and the output contract of the comment
//! and access views.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::Serialize;
use systemprompt_extension::mcp::{McpOutputSchema, ReferenceRelation, SessionReference};

use super::outputs::{DocumentItem, document_reference, documents_output};
use crate::views::{AccessOutput, CommentOutput};

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct DocumentAck {
    #[serde(flatten)]
    pub document: DocumentItem,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trashed: bool,
}
documents_output!(DocumentAck, "documents_document", |this| vec![
    document_reference(
        &this.document.document_id,
        &this.document.name,
        ReferenceRelation::Changed,
    )
]);
documents_output!(CommentOutput, "documents_comment");
documents_output!(AccessOutput, "documents_access");
