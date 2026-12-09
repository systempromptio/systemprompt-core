//! A fact's provenance in words a person reads: the sources-view row its
//! origin counts under, the named origin (a document's display name, an
//! external system) and the person it came from, with that person's display
//! name. Names come from the subject store; a name it does not hold is absent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_identifiers::UserId;
use systemprompt_models::brain::views::FactProvenance;
use systemprompt_models::brain::{DOCUMENT_SUBJECT_KIND, FactSource, SubjectKey};

use super::sources::source_of;
use crate::recall::visible::PERSON_SUBJECT_KIND;

fn person(source: &FactSource) -> Option<&UserId> {
    match source {
        FactSource::EnteredBy { user_id } => Some(user_id),
        FactSource::Session { owner, .. } => Some(owner),
        _ => None,
    }
}

/// The subject keys whose display names a fact's provenance reads.
#[must_use]
pub fn provenance_keys(source: &FactSource) -> Vec<SubjectKey> {
    let document = source
        .document_id()
        .map(|id| SubjectKey::new(DOCUMENT_SUBJECT_KIND, id.as_str()));
    let user = person(source).map(|id| SubjectKey::new(PERSON_SUBJECT_KIND, id.as_str()));
    document.into_iter().chain(user).collect()
}

#[must_use]
pub fn provenance(source: &FactSource, names: &BTreeMap<SubjectKey, String>) -> FactProvenance {
    let (source_id, source_name) = source_of(source.class());
    let named = |kind: &str, id: &str| names.get(&SubjectKey::new(kind, id)).cloned();
    let origin_name = match source {
        FactSource::External { system, .. } => Some(system.clone()),
        _ => source
            .document_id()
            .and_then(|id| named(DOCUMENT_SUBJECT_KIND, id.as_str())),
    };
    let by = person(source).cloned();
    let by_name = by
        .as_ref()
        .and_then(|id| named(PERSON_SUBJECT_KIND, id.as_str()));
    FactProvenance {
        source_id: source_id.to_owned(),
        source_name: source_name.to_owned(),
        origin_name,
        by,
        by_name,
    }
}
