//! [`SignedIn`]: the signed-in session every feature surface is built from.
//!
//! The session's streams follow the app: a task owned here hands each
//! foreground and background the app reports to the session, which opens
//! and closes every stream of every feature machine built from it. Dropping
//! the last handle ends that task.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::session::{Session, SessionAction};
use systemprompt_traits::OwnedTask;

use crate::error::MobileError;
use crate::lifecycle::{AppState, Lifecycle};
use crate::runtime;

/// The session of the user signed in on this app.
pub struct SignedIn {
    session: Session,
    _presence: OwnedTask<()>,
}

impl fmt::Debug for SignedIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedIn")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

impl SignedIn {
    pub fn follow(session: Session, lifecycle: &Lifecycle) -> Result<Arc<Self>, MobileError> {
        let mut presence = lifecycle.subscribe();
        let follower = session.clone();
        let _entered = runtime::runtime()?.enter();
        let task = OwnedTask::spawn("mobile-presence", async move {
            loop {
                let state = *presence.borrow_and_update();
                match state {
                    AppState::Foreground => follower.act(SessionAction::Foreground).await,
                    AppState::Background | AppState::ShutDown => {
                        follower.act(SessionAction::Background).await;
                    },
                }
                if state == AppState::ShutDown || presence.changed().await.is_err() {
                    return;
                }
            }
        });
        Ok(Arc::new(Self {
            session,
            _presence: task,
        }))
    }

    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    pub fn context(&self) -> Result<ClientContext, MobileError> {
        self.session.context().ok_or(MobileError::NotSignedIn)
    }
}
