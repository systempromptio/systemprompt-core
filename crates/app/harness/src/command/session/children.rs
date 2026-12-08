//! How the session projection keeps a child session's events apart: a
//! message, part, delta, status, error or todo list of a session other than
//! the run's root is projected by that child's own projection, and each AG-UI
//! event it yields is written as a `child` line naming the child. A held
//! call, a question or a desk request is not routed: the instance answers it
//! through the root run whichever session asked. A child's own children are
//! projected as children of the run's root.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::store::SessionId;
use systemprompt_models::sessions::RemoteRoleLine;

use super::SessionProjection;
use crate::command::event::RunEvent;

fn session_of(run: &RunEvent) -> Option<&SessionId> {
    match run {
        RunEvent::Message { message } => Some(message.session_id()),
        RunEvent::Part { part } => Some(&part.session_id),
        RunEvent::PartDelta { session_id, .. }
        | RunEvent::Status { session_id, .. }
        | RunEvent::Error { session_id, .. }
        | RunEvent::Todos { session_id, .. } => Some(session_id),
        _ => None,
    }
}

impl SessionProjection {
    pub(super) fn routed(&mut self, run: &RunEvent) -> Option<Vec<RemoteRoleLine>> {
        let session = session_of(run)?;
        let root = self.root.as_ref()?;
        if root == session {
            return None;
        }
        let child = session.clone();
        let lines = self.children.entry(child.clone()).or_default().project(run);
        Some(
            lines
                .into_iter()
                .filter_map(|line| match line {
                    RemoteRoleLine::Event { event } => Some(RemoteRoleLine::Child {
                        child_session: child.clone(),
                        event,
                    }),
                    _ => None,
                })
                .collect(),
        )
    }
}
