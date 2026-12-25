//! Subjects a document can be shared with, as plain structs.
//!
//! [`subjects_search_view`] searches one subject kind by name or id: `user`,
//! `role`, or a registered subject dimension such as a group or project. An
//! empty query lists the kind. A dimension whose provider cannot list its
//! values answers `searchable: false` and no subjects.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::Serialize;
use systemprompt_files::documents::{DocumentService, DocumentsError, MAX_SUBJECT_SEARCH};

pub const DEFAULT_SUBJECTS: usize = MAX_SUBJECT_SEARCH;

/// One subject: `value` is what a grant names, `display_name` what a person
/// reads.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SubjectItem {
    pub value: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SubjectsOutput {
    pub kind: String,
    pub searchable: bool,
    pub subjects: Vec<SubjectItem>,
}

pub async fn subjects_search_view(
    service: &DocumentService,
    kind: &str,
    query: &str,
    limit: usize,
) -> Result<SubjectsOutput, DocumentsError> {
    let found = service.access().search_subjects(kind, query, limit).await?;
    Ok(SubjectsOutput {
        kind: found.kind,
        searchable: found.searchable,
        subjects: found
            .matches
            .into_iter()
            .map(|subject| SubjectItem {
                value: subject.value,
                display_name: subject.display,
                detail: subject.detail,
            })
            .collect(),
    })
}
