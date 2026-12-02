//! Whether a credential a routine names is there for it to use.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{CredentialRef, MANAGED_TYPE};
use crate::model::{RoutineCredential, RoutineCredentialKind};

/// The state of one credential reference against the user's saved credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialGrant {
    Granted,
    Missing,
    OtherKind,
    Managed,
}

pub fn grant_of(reference: &CredentialRef, saved: &[RoutineCredential]) -> CredentialGrant {
    let Some(found) = saved
        .iter()
        .find(|item| item.name == reference.name.as_str())
    else {
        return CredentialGrant::Missing;
    };
    if found.cloud || found.kind == MANAGED_TYPE {
        return CredentialGrant::Managed;
    }
    match RoutineCredentialKind::parse(&found.kind) {
        Some(kind) if reference.kinds.contains(&kind) => CredentialGrant::Granted,
        _ => CredentialGrant::OtherKind,
    }
}

pub fn grants_of(
    references: &[CredentialRef],
    saved: &[RoutineCredential],
) -> Vec<CredentialGrant> {
    references
        .iter()
        .map(|reference| grant_of(reference, saved))
        .collect()
}
