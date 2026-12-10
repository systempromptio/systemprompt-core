//! Which engine sessions a record follows: its root and every session whose
//! parent chain reaches the root. The set is seeded with the root and the
//! descendants the store holds when it is first asked about that root, or
//! with the sessions a baseline restated; a session created or updated under
//! a member joins it, and a deleted one leaves it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use systemprompt_engine::store::{Change, SessionId, Store, StoreError};
use systemprompt_models::session::Session;

#[derive(Debug, Default)]
pub(crate) struct Lineage {
    root: Option<SessionId>,
    members: BTreeSet<SessionId>,
}

impl Lineage {
    pub(crate) const fn new() -> Self {
        Self {
            root: None,
            members: BTreeSet::new(),
        }
    }

    pub(crate) fn of(root: &SessionId, baseline: &[Change]) -> Self {
        let mut members: BTreeSet<SessionId> = baseline
            .iter()
            .filter_map(|change| match change {
                Change::SessionUpdated(session) => Some(session.id.clone()),
                _ => None,
            })
            .collect();
        members.insert(root.clone());
        Self {
            root: Some(root.clone()),
            members,
        }
    }

    pub(crate) fn admits(&mut self, store: &Store, root: &SessionId, change: &Change) -> bool {
        if self.root.as_ref() != Some(root) {
            *self = Self::seeded(store, root);
        }
        match change {
            Change::SessionCreated(session) | Change::SessionUpdated(session) => {
                let inside = self.members.contains(&session.id)
                    || session
                        .parent_id
                        .as_ref()
                        .is_some_and(|parent| self.members.contains(parent));
                if inside {
                    self.members.insert(session.id.clone());
                }
                inside
            },
            Change::SessionDeleted { id, .. } if id == root => true,
            Change::SessionDeleted { id, .. } => self.members.remove(id),
            other => other
                .session_id()
                .is_some_and(|session| self.members.contains(session)),
        }
    }

    fn seeded(store: &Store, root: &SessionId) -> Self {
        let mut members = BTreeSet::from([root.clone()]);
        match store.get_session(root) {
            Ok(Some(row)) => match lineage_of(store, row) {
                Ok(sessions) => members.extend(sessions.into_iter().map(|session| session.id)),
                Err(error) => {
                    tracing::warn!(%root, %error, "the sessions below the root could not be read");
                },
            },
            Ok(None) => {},
            Err(error) => {
                tracing::warn!(%root, %error, "the root session could not be read");
            },
        }
        Self {
            root: Some(root.clone()),
            members,
        }
    }
}

pub(crate) fn lineage_of(store: &Store, root: Session) -> Result<Vec<Session>, StoreError> {
    let mut found = vec![root];
    let mut next = 0;
    while let Some(parent) = found.get(next).map(|session| session.id.clone()) {
        next += 1;
        for child in store.child_sessions(&parent)? {
            if found.iter().all(|seen| seen.id != child.id) {
                found.push(child);
            }
        }
    }
    Ok(found)
}
