//! Which facts the list shows: a kind, a subject and any of several statuses,
//! read one page of `PAGE_SIZE` at a time.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::FactKindId;
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_models::brain::client::FactQuery;
use systemprompt_models::brain::{FactStatus, SubjectKey, SubjectKeyError};

pub const PAGE_SIZE: u32 = 50;

/// Why a typed filter is not one the instance accepts.
#[derive(Debug, thiserror::Error)]
pub enum FilterError {
    #[error("the kind filter is not a fact kind")]
    Kind {
        #[source]
        source: IdValidationError,
    },
    #[error("the subject filter is not a subject key")]
    Subject {
        #[source]
        source: SubjectKeyError,
    },
}

/// The listing filter; statuses are kept in [`FactStatus::ALL`] order and
/// none means any status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FactFilter {
    pub kind: Option<FactKindId>,
    pub subject: Option<SubjectKey>,
    pub statuses: Vec<FactStatus>,
}

impl FactFilter {
    pub fn parse_kind(text: &str) -> Result<Option<FactKindId>, FilterError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        FactKindId::try_new(text)
            .map(Some)
            .map_err(|source| FilterError::Kind { source })
    }

    pub fn parse_subject(text: &str) -> Result<Option<SubjectKey>, FilterError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        text.parse::<SubjectKey>()
            .map(Some)
            .map_err(|source| FilterError::Subject { source })
    }

    #[must_use]
    pub fn has_status(&self, status: FactStatus) -> bool {
        self.statuses.contains(&status)
    }

    pub fn toggle_status(&mut self, status: FactStatus) {
        let selected = !self.has_status(status);
        self.statuses = FactStatus::ALL
            .into_iter()
            .filter(|known| {
                if *known == status {
                    selected
                } else {
                    self.statuses.contains(known)
                }
            })
            .collect();
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.kind.is_none() && self.subject.is_none() && self.statuses.is_empty()
    }
}

impl From<(&FactFilter, Option<String>)> for FactQuery {
    fn from((filter, after): (&FactFilter, Option<String>)) -> Self {
        Self {
            kind: filter.kind.clone(),
            subject: filter.subject.clone(),
            statuses: filter.statuses.clone(),
            limit: Some(PAGE_SIZE),
            after,
            ..Self::default()
        }
    }
}
