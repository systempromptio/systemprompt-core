//! [`SessionPublishing`]: the publishing of one held session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::PoisonError;

use systemprompt_engine::run::publish::PublishState;
use systemprompt_identifiers::ContextId;
use systemprompt_traits::OwnedTask;
use tokio::sync::watch;

use super::hub::Targets;

/// The publishing of one session while it is held.
///
/// It holds the session's record id on the instance and where its upload
/// stands. Dropping it stops the publishing; what is journaled is sent when
/// the session is attached again.
pub struct SessionPublishing {
    pub(super) context_id: ContextId,
    pub(super) state: watch::Receiver<PublishState>,
    pub(super) targets: Targets,
    pub(super) _tasks: [OwnedTask<()>; 2],
}

impl std::fmt::Debug for SessionPublishing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionPublishing")
            .field("context_id", &self.context_id)
            .finish_non_exhaustive()
    }
}

impl SessionPublishing {
    #[must_use]
    pub const fn context_id(&self) -> &ContextId {
        &self.context_id
    }

    #[must_use]
    pub fn state(&self) -> watch::Receiver<PublishState> {
        self.state.clone()
    }
}

impl Drop for SessionPublishing {
    fn drop(&mut self) {
        self.targets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.context_id);
    }
}
