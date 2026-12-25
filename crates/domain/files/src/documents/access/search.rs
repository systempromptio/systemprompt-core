//! Searching and validating grant subjects.
//!
//! Users are matched by name, display name, email or id through the
//! [`SubjectDirectory`](super::SubjectDirectory), people only: a service
//! account is never a user subject. A lookup by id names at most
//! [`MAX_SUBJECT_SEARCH`] distinct users and answers only the active people
//! among them, in the order asked. Roles come from the role catalogue the
//! directory holds; a dimension's values come from its provider when the
//! provider can enumerate them. A dimension that cannot is reported as not
//! searchable, and validating a value against it answers
//! [`SubjectValidation::Unenumerable`] for the caller to decide.
//!
//! A role or dimension value matches when every word of the query starts a
//! word of its value or of its display name, in any order, ignoring case and
//! the common Latin accents; `-`, `_`, `.` and `/` separate words as spaces
//! do. An empty query matches every value, and matches keep the order they
//! were listed in. Validation compares the value alone, never the display
//! name.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;
use systemprompt_models::authz::SubjectValue;

use super::directory::SubjectMatch;
use super::service::DocumentAccessService;
use super::subjects::{ROLE_KIND, USER_KIND};
use crate::documents::error::DocumentsError;

pub const MAX_SUBJECT_SEARCH: usize = 20;

/// The subjects of one kind matching a search. `searchable` is `false` for
/// a dimension whose provider cannot list its values; `matches` is then
/// empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectSearch {
    pub kind: String,
    pub searchable: bool,
    pub matches: Vec<SubjectMatch>,
}

/// The outcome of checking a subject value against its kind.
///
/// `Unenumerable` is a dimension whose provider cannot list its values, so the
/// value can be neither confirmed nor refused; the caller chooses what that
/// means for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectValidation {
    Valid,
    Invalid,
    Unenumerable,
}

const fn fold_accent(c: char) -> Option<char> {
    match c {
        '\u{300}'..='\u{36f}' => None,
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => Some('a'),
        'é' | 'è' | 'ë' | 'ê' => Some('e'),
        'í' | 'ì' | 'ï' | 'î' => Some('i'),
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => Some('o'),
        'ú' | 'ù' | 'ü' | 'û' => Some('u'),
        'ý' | 'ÿ' => Some('y'),
        'ñ' => Some('n'),
        'ç' => Some('c'),
        other => Some(other),
    }
}

fn folded_words(text: &str) -> Vec<String> {
    let folded: String = text
        .to_lowercase()
        .chars()
        .filter_map(fold_accent)
        .collect();
    folded
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '.' | '/'))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn word_matches(values: Vec<SubjectValue>, query: &str, limit: usize) -> Vec<SubjectMatch> {
    let query = folded_words(query);
    values
        .into_iter()
        .filter(|subject| {
            let mut words = folded_words(&subject.value);
            words.extend(folded_words(&subject.display_name));
            query
                .iter()
                .all(|prefix| words.iter().any(|word| word.starts_with(prefix.as_str())))
        })
        .take(limit)
        .map(|subject| SubjectMatch {
            value: subject.value,
            display: subject.display_name,
            detail: None,
        })
        .collect()
}

impl DocumentAccessService {
    pub async fn search_subjects(
        &self,
        kind: &str,
        query: &str,
        limit: usize,
    ) -> Result<SubjectSearch, DocumentsError> {
        let limit = limit.clamp(1, MAX_SUBJECT_SEARCH);
        let matches = match kind {
            USER_KIND => Some(self.directory.search_users(query, limit).await?),
            ROLE_KIND => Some(word_matches(self.directory.roles().await?, query, limit)),
            _ => self
                .dimension_values(kind)
                .await?
                .map(|values| word_matches(values, query, limit)),
        };
        Ok(SubjectSearch {
            kind: kind.to_owned(),
            searchable: matches.is_some(),
            matches: matches.unwrap_or_default(),
        })
    }

    pub async fn find_people(&self, users: &[UserId]) -> Result<Vec<SubjectMatch>, DocumentsError> {
        let mut distinct: Vec<UserId> = Vec::with_capacity(users.len());
        for user in users {
            if !distinct.contains(user) {
                distinct.push(user.clone());
            }
        }
        if distinct.len() > MAX_SUBJECT_SEARCH {
            return Err(DocumentsError::InvalidParams {
                detail: "a people lookup names at most 20 user ids",
            });
        }
        if distinct.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.directory.find_people(&distinct).await?)
    }

    pub async fn validate_subject(
        &self,
        kind: &str,
        value: &str,
    ) -> Result<SubjectValidation, DocumentsError> {
        let known = match kind {
            USER_KIND => self.directory.is_person(&UserId::new(value)).await?,
            ROLE_KIND => self
                .directory
                .roles()
                .await?
                .iter()
                .any(|role| role.value == value),
            _ => match self.dimension_values(kind).await? {
                Some(values) => values.iter().any(|known| known.value == value),
                None => return Ok(SubjectValidation::Unenumerable),
            },
        };
        Ok(if known {
            SubjectValidation::Valid
        } else {
            SubjectValidation::Invalid
        })
    }

    async fn dimension_values(
        &self,
        kind: &str,
    ) -> Result<Option<Vec<SubjectValue>>, DocumentsError> {
        let dimension = self
            .subjects
            .dimensions()
            .iter()
            .find(|dimension| dimension.rule_type.as_str() == kind)
            .cloned()
            .ok_or_else(|| DocumentsError::UnknownSubjectKind {
                kind: kind.to_owned(),
            })?;
        Ok(self.subjects.known_values(&dimension).await?)
    }
}
