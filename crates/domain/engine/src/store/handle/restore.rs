//! Rebuilding the working copy from the record: recorded changes are applied
//! as they were written, publishing nothing and stamping no time. A rewritten
//! row is taken whole, a removal cascades as a live one does, a todo list
//! replaces the last, and a streamed delta is skipped (the part it grew is
//! recorded whole).
//!
//! A baseline restates one root session and every session below it whole.
//! Its first change is flagged; the root is the session of the first change
//! after the flag that names one. Before it is applied, the root's messages,
//! parts, todos and artifacts are dropped, and every session below the root
//! is dropped with its contents: a descendant the baseline does not restate
//! is gone, and one it restates is written again. The root is no longer
//! index-only once its baseline is applied.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::change::Change;
use crate::store::handle::Store;
use crate::store::id::SessionId;
use crate::store::state::State;

/// One change as the record holds it. `baseline` marks the first change of a
/// restatement of one root session and its descendants: the root's contents
/// and every descendant the store held are dropped before it is applied.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub change: Change,
    pub baseline: bool,
}

impl Store {
    pub fn restore(&self, changes: impl IntoIterator<Item = Change>) {
        self.restore_recorded(changes.into_iter().map(|change| Recorded {
            change,
            baseline: false,
        }));
    }

    pub fn restore_recorded(&self, recorded: impl IntoIterator<Item = Recorded>) {
        self.quiet(|state| {
            let mut resetting = false;
            for Recorded { change, baseline } in recorded {
                resetting |= baseline;
                if resetting && let Some(session) = change.session_id() {
                    let root = session.clone();
                    state.forget_lineage(&root);
                    state.index_only.remove(&root);
                    resetting = false;
                }
                apply(state, change);
            }
        });
    }

    pub fn forget_session(&self, id: &SessionId) {
        self.quiet(|state| state.forget_contents(id));
    }
}

fn apply(state: &mut State, change: Change) {
    match change {
        Change::ProjectUpdated(project) => {
            state.projects.insert(project.id.clone(), project);
        },
        Change::ProjectDeleted { id } => {
            state.remove_project(&id);
        },
        Change::SessionCreated(session) | Change::SessionUpdated(session) => {
            state.sessions.insert(session.id.clone(), *session);
        },
        Change::SessionDeleted { id, .. } => {
            state.remove_tree(&id);
        },
        Change::MessageUpdated(message) => {
            state.set_message(message);
        },
        Change::MessageRemoved { message_id, .. } => {
            state.remove_message(&message_id);
        },
        Change::PartUpdated(part) => {
            state.put_part(part);
        },
        Change::PartRemoved { part_id, .. } => {
            state.remove_part(&part_id);
        },
        Change::TodosUpdated { session_id, todos } => state.set_todos(&session_id, todos),
        Change::ArtifactUpdated(artifact) => state.put_artifact(artifact),
        Change::ArtifactRemoved { artifact_id, .. } => {
            state.remove_artifact(&artifact_id);
        },
        Change::PartDelta { .. } => {},
    }
}
