//! Who a grant names when the caller wrote a person, not an id.
//!
//! A `user` subject value is searched among active people
//! ([`DocumentAccessService::search_subjects`]): a person whose id, handle
//! or verified address is the value is taken at once; otherwise the value is
//! read as a name, and a person whose display name, or its first word, is the
//! value (case ignored) is the subject when exactly one is. More than one is
//! refused with the candidates, each by name, handle or address, and id, so
//! the caller can ask again with the one it means. A value that names no one
//! is passed on as written, for the grant to refuse as it always has.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use systemprompt_files::documents::{DocumentService, MAX_SUBJECT_SEARCH, SubjectMatch};

use super::refusal::refusal;
use super::support::tool_error;
use crate::USER_SUBJECT_KIND;
use crate::refusal::RefusalCode;

pub(super) async fn resolve_subject(
    service: &DocumentService,
    kind: &str,
    value: String,
) -> Result<String, McpError> {
    let wanted = value.trim();
    if kind != USER_SUBJECT_KIND || wanted.is_empty() {
        return Ok(value);
    }
    let found = service
        .access()
        .search_subjects(USER_SUBJECT_KIND, wanted, MAX_SUBJECT_SEARCH)
        .await
        .map_err(tool_error)?;
    if let Some(exact) = found.matches.iter().find(|candidate| {
        candidate.value == wanted
            || candidate
                .detail
                .as_deref()
                .is_some_and(|detail| detail.eq_ignore_ascii_case(wanted))
    }) {
        return Ok(exact.value.clone());
    }
    let named: Vec<&SubjectMatch> = found
        .matches
        .iter()
        .filter(|candidate| names(candidate, wanted))
        .collect();
    match named.as_slice() {
        [] => Ok(value),
        [one] => Ok(one.value.clone()),
        many => Err(refusal(
            RefusalCode::UnknownSubject,
            ambiguous(wanted, many),
        )),
    }
}

fn names(candidate: &SubjectMatch, wanted: &str) -> bool {
    let wanted = wanted.to_lowercase();
    let display = candidate.display.trim().to_lowercase();
    display == wanted
        || display
            .split_whitespace()
            .next()
            .is_some_and(|first| first == wanted)
}

fn ambiguous(wanted: &str, candidates: &[&SubjectMatch]) -> String {
    let listed: Vec<String> = candidates
        .iter()
        .map(|candidate| {
            candidate.detail.as_deref().map_or_else(
                || format!("{} (user id {})", candidate.display, candidate.value),
                |detail| {
                    format!(
                        "{} <{detail}> (user id {})",
                        candidate.display, candidate.value
                    )
                },
            )
        })
        .collect();
    format!(
        "\"{wanted}\" names {} people; share again with subject_value set to the user id of \
         the one you mean: {}",
        candidates.len(),
        listed.join("; ")
    )
}
