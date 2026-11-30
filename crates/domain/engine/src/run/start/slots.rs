//! The unconfined engine's side of the user's writer registry.
//!
//! An unconfined writing session takes the registry slot of the root it
//! writes (the repository's working tree, or its directory when it is no
//! repository) before it is placed, and this process keeps the slot for as
//! long as the session holds its writer slot in the store. A root a live
//! writer in another process holds (a sandboxed run's launcher above all,
//! which the store cannot see) sends a session in a repository to its own
//! working copy, and refuses one elsewhere with
//! [`IsolationRefused::HeldElsewhere`]. Only when the lock that blocks is the
//! exact slot (same device and inode) this process already keeps for that
//! same root is the decision left to the store's second-writer rule, which
//! knows those writers by session; a slot of this process that merely
//! overlaps the blocking root counts as held elsewhere, since the store rule
//! sees only exact roots.
//! Confined sessions take no slot here: their launcher holds it.
//!
//! The invariant: a session is recorded as writer of a root only while it
//! holds that root's slot (here, or in its launcher when confined). Start
//! takes the slot before the record is written; every later change of a
//! session's root (a prompt in another directory) goes through [`follow`],
//! which takes the new root's slot before the old one is released.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

use crate::environment::ExecutionMode;
use crate::store::SessionId;
use crate::workspace::isolation::{
    IsolationRefused, RegistryError, RegistrySlot, WorkspaceIsolation, WriterRegistry,
};

struct Kept {
    ticket: u64,
    session: Option<SessionId>,
    slot: RegistrySlot,
}

static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
static TICKETS: AtomicU64 = AtomicU64::new(1);

// Why: What the registry says about a starting writer.
#[derive(Debug)]
pub(super) enum Scope {
    Free(Option<u64>),
    HeldElsewhere(PathBuf),
}

// Why: Takes the registry slot of `root` for an unconfined writer, keeping it
// under a ticket until the session it belongs to is known.
pub(super) fn take(
    mode: ExecutionMode,
    writes: bool,
    root: &Path,
) -> Result<Scope, IsolationRefused> {
    if mode != ExecutionMode::Unrestricted || !writes {
        return Ok(Scope::Free(None));
    }
    let refused = |error: RegistryError| IsolationRefused::Registry {
        reason: error.to_string(),
    };
    let registry = WriterRegistry::user().map_err(refused)?;
    match registry.take(root, false) {
        Ok(slot) => {
            let ticket = TICKETS.fetch_add(1, Ordering::Relaxed);
            KEPT.lock().push(Kept {
                ticket,
                session: None,
                slot,
            });
            Ok(Scope::Free(Some(ticket)))
        },
        Err(RegistryError::Held { root: blocking }) => {
            let here = KEPT
                .lock()
                .iter()
                .any(|kept| kept.slot.is(&blocking) && kept.slot.is(root));
            Ok(if here {
                Scope::Free(None)
            } else {
                Scope::HeldElsewhere(blocking)
            })
        },
        Err(error) => Err(refused(error)),
    }
}

// Why: The placement a starting session may ask for given the registry: as
// asked when its root is free or held by this process, its own working copy
// when another process writes in its repository, refused outside one.
pub(super) fn placed(
    (mode, writes, is_repository): (ExecutionMode, bool, bool),
    root: &Path,
    requested: Option<WorkspaceIsolation>,
) -> Result<(Option<WorkspaceIsolation>, Option<u64>), IsolationRefused> {
    match take(mode, writes, root)? {
        Scope::Free(ticket) => Ok((requested, ticket)),
        Scope::HeldElsewhere(_) if is_repository => Ok((Some(WorkspaceIsolation::Worktree), None)),
        Scope::HeldElsewhere(root) => Err(IsolationRefused::HeldElsewhere { root }),
    }
}

// Why: Gives a ticket's slot to the session that now holds the writer slot,
// or releases it when the session did not become a writer.
pub(super) fn settle(ticket: Option<u64>, session: Option<&SessionId>) {
    let Some(ticket) = ticket else {
        return;
    };
    let mut kept = KEPT.lock();
    match session {
        Some(session) => {
            for entry in kept.iter_mut().filter(|entry| entry.ticket == ticket) {
                entry.session = Some(session.clone());
            }
        },
        None => kept.retain(|entry| entry.ticket != ticket),
    }
}

// Why: How a started writing session may write `root`: `Held` when it is
// confined (its launcher holds the slot) or keeps the exact slot already,
// `Taken` when the slot was taken under the ticket, `Others` when another
// session of this process keeps it, so the store's second-writer rule must
// find that writer or the claim is refused.
#[derive(Debug)]
pub(super) enum Follow {
    Held,
    Taken(u64),
    Others,
}

// Why: The one gate every change of a started session's root goes through,
// so a session is recorded as writer of a root only while it holds that
// root's slot: the slot it keeps is used when it is `root`'s, otherwise the
// slot of `root` is taken first and a root held elsewhere refuses.
pub(super) fn follow(
    mode: ExecutionMode,
    session: &SessionId,
    root: &Path,
) -> Result<Follow, IsolationRefused> {
    if mode != ExecutionMode::Unrestricted || keeps(session, root) {
        return Ok(Follow::Held);
    }
    match take(mode, true, root)? {
        Scope::Free(Some(ticket)) => Ok(Follow::Taken(ticket)),
        Scope::Free(None) => Ok(Follow::Others),
        Scope::HeldElsewhere(root) => Err(IsolationRefused::HeldElsewhere { root }),
    }
}

// Why: Gives a moved session the slot of its new root, and only then
// releases every other slot it kept.
pub(super) fn moved(ticket: u64, session: &SessionId) {
    let mut kept = KEPT.lock();
    for entry in kept.iter_mut().filter(|entry| entry.ticket == ticket) {
        entry.session = Some(session.clone());
    }
    kept.retain(|entry| entry.ticket == ticket || entry.session.as_ref() != Some(session));
}

fn keeps(session: &SessionId, root: &Path) -> bool {
    KEPT.lock()
        .iter()
        .any(|entry| entry.session.as_ref() == Some(session) && entry.slot.is(root))
}

pub(super) fn release(session: &SessionId) {
    KEPT.lock()
        .retain(|entry| entry.session.as_ref() != Some(session));
}
