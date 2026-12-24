//! The `documents_subjects` tool finds subjects to share a document with.
//!
//! It searches one subject kind by name or id through
//! [`subjects_search_view`]: `user`, `role`, or a registered subject dimension
//! such as a group, project or organization. No query lists the kind, and
//! `searchable: false` says the kind cannot be listed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use systemprompt_identifiers::McpExecutionId;
use systemprompt_mcp::McpToolHandler;
use systemprompt_models::execution::context::RequestContext;

use super::DocumentsMcpTools;
use super::inputs::SubjectsInput;
use super::support::{caller, tool_error};
use crate::documents::views::{DEFAULT_SUBJECTS, SubjectsOutput, subjects_search_view};

#[derive(Debug, Clone, Copy)]
pub struct SubjectsHandler<'a> {
    pub tools: &'a DocumentsMcpTools,
}

impl McpToolHandler for SubjectsHandler<'_> {
    type Input = SubjectsInput;
    type Output = SubjectsOutput;

    fn tool_name(&self) -> &'static str {
        "documents_subjects"
    }

    fn description(&self) -> &'static str {
        "Find roles, groups, projects or organizations to share with, by name or id. Guide: sharing."
    }

    fn read_only(&self) -> bool {
        true
    }

    async fn handle(
        &self,
        input: SubjectsInput,
        ctx: &RequestContext,
        _exec_id: &McpExecutionId,
    ) -> Result<(SubjectsOutput, String), McpError> {
        caller(ctx)?;
        let limit = input
            .limit
            .map_or(Ok(DEFAULT_SUBJECTS), usize::try_from)
            .unwrap_or(1);
        let query = input.query.as_deref().unwrap_or_default();
        let found = subjects_search_view(self.tools.service(), &input.kind, query, limit)
            .await
            .map_err(tool_error)?;
        let summary = if found.searchable {
            format!("{} subjects", found.subjects.len())
        } else {
            format!("{} subjects cannot be listed", found.kind)
        };
        Ok((found, summary))
    }
}
