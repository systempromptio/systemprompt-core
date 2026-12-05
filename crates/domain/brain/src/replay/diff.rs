//! The pure diff of a dry run: each fact the replay would have written is
//! compared with the stored fact of the same `(kind, identity_hash)`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::FactKindId;
use systemprompt_models::brain::{FactStatus, ReplayChange, ReplayReport};

/// One fact's identity, statement and status, replayed or stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactState {
    pub kind: FactKindId,
    pub identity_hash: String,
    pub statement_hash: String,
    pub status: FactStatus,
}

#[must_use]
pub fn classify(replayed: &FactState, stored: Option<&FactState>) -> ReplayChange {
    let Some(stored) = stored else {
        return ReplayChange::Create;
    };
    if replayed.status == FactStatus::Disputed && stored.status != FactStatus::Disputed {
        return ReplayChange::Dispute;
    }
    if replayed.statement_hash != stored.statement_hash || replayed.status != stored.status {
        return ReplayChange::Revise;
    }
    ReplayChange::Unchanged
}

pub fn tally(report: &mut ReplayReport, replayed: &[FactState], stored: &[FactState]) {
    let stored: HashMap<(&FactKindId, &str), &FactState> = stored
        .iter()
        .map(|s| ((&s.kind, s.identity_hash.as_str()), s))
        .collect();
    for fact in replayed {
        let change = classify(
            fact,
            stored
                .get(&(&fact.kind, fact.identity_hash.as_str()))
                .copied(),
        );
        report
            .per_kind
            .entry(fact.kind.clone())
            .or_default()
            .record(change);
        match change {
            ReplayChange::Create => report.would_create += 1,
            ReplayChange::Revise => report.would_revise += 1,
            ReplayChange::Dispute => report.would_dispute += 1,
            ReplayChange::Unchanged => report.unchanged += 1,
        }
    }
}
