//! Sessions the working copy holds as rows only: a host restores the rows of
//! its earlier root sessions and their descendants so its session lists are
//! drawn at start, and marks each such root index-only until its content
//! (messages, parts, todos, artifacts) is restored from the record. A baseline
//! restored for a root clears its mark, as does removing the root.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::handle::Store;
use crate::store::id::SessionId;

impl Store {
    pub fn mark_index_only(&self, root: &SessionId) {
        self.quiet(|state| state.index_only.insert(root.clone()));
    }

    pub fn is_index_only(&self, root: &SessionId) -> bool {
        self.quiet(|state| state.index_only.contains(root))
    }

    pub fn clear_index_only(&self, root: &SessionId) {
        self.quiet(|state| state.index_only.remove(root));
    }

    pub fn root_of(&self, id: &SessionId) -> Option<SessionId> {
        self.quiet(|state| {
            let mut current = state.sessions.get(id)?;
            for _ in 0..state.sessions.len() {
                let Some(parent) = current
                    .parent_id
                    .as_ref()
                    .and_then(|parent| state.sessions.get(parent))
                else {
                    return Some(current.id.clone());
                };
                current = parent;
            }
            Some(current.id.clone())
        })
    }
}
