//! The store writes of a session's start record: its placement and writer
//! slot, its working copy once made, its refusal, and the runtime's copy of
//! its grants. Each is one store write transaction that reads what it
//! decides on, so two engines over one store, in two processes, never both
//! see a repository without a writer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::environment::{Exceeds, ExecutionMode, InstanceSandboxCeiling, WidenPolicyRequest};
use crate::store::{SessionId, Store, StoreError};
use crate::workspace::isolation::{IsolationRefused, WorkspaceIsolation, required_isolation};
use serde_json::Value;
use systemprompt_models::session::Session;
use systemprompt_models::sessions::SessionIsolation;

use super::confined::ConfinementRefused;
use super::record::{
    self, HOLDER, ISOLATION, MODE, REFUSED, RecordError, SANDBOX, SandboxRecord, WRITER,
};
use super::{holder, isolate, slots};
use crate::run::db::Db;
use crate::run::error::EngineError;
use crate::run::inner::Inner;

pub(super) async fn working_copy(
    db: &Db,
    id: &SessionId,
    directory: PathBuf,
    isolation: &SessionIsolation,
) -> Result<Session, EngineError> {
    let value = serde_json::to_value(isolation).map_err(StoreError::from)?;
    let key = id.clone();
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.directory = directory;
            session.metadata.insert(ISOLATION.to_owned(), value);
        })
    })
    .await
}

// Why: A resumed confined session and every session below it take their
// mode and sandbox record from the launcher's statement, whatever the
// rebuilt store held for them.
pub(super) fn restate_tree(
    store: &Store,
    root: &SessionId,
    mode: &Value,
    sandbox: &Value,
) -> crate::store::Result<Session> {
    let mut tree = vec![root.clone()];
    let mut next = 0;
    while let Some(parent) = tree.get(next).cloned() {
        next += 1;
        for child in store.child_sessions(&parent)? {
            if !tree.contains(&child.id) {
                tree.push(child.id);
            }
        }
    }
    for below in tree.iter().skip(1) {
        store.update_session(below, |session| {
            session.metadata.insert(MODE.to_owned(), mode.clone());
            session.metadata.insert(SANDBOX.to_owned(), sandbox.clone());
        })?;
    }
    store.update_session(root, |session| {
        session.metadata.insert(MODE.to_owned(), mode.clone());
        session.metadata.insert(SANDBOX.to_owned(), sandbox.clone());
    })
}

pub(super) async fn refuse(db: &Db, id: &SessionId, reason: &str) -> Result<(), EngineError> {
    slots::release(id);
    let (key, reason) = (id.clone(), Value::String(reason.to_owned()));
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.metadata.insert(REFUSED.to_owned(), reason);
            session.metadata.remove(WRITER);
            session.metadata.remove(HOLDER);
        })
    })
    .await?;
    Ok(())
}

pub(super) async fn release_writer(db: &Db, id: &SessionId) -> Result<(), EngineError> {
    slots::release(id);
    let key = id.clone();
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.metadata.remove(WRITER);
            session.metadata.remove(HOLDER);
        })
    })
    .await?;
    Ok(())
}

// Why: Adds an approved widening to the runtime's copy of the session's record
// in one store update, so two grants made at once are both shown. The copy
// is for display: the launcher records the grant it saw approved in its own
// store, and only that record decides the next launch.
pub(crate) async fn grant(
    db: &Db,
    id: &SessionId,
    request: WidenPolicyRequest,
    current: Option<InstanceSandboxCeiling>,
) -> Result<Result<SandboxRecord, GrantRefused>, EngineError> {
    let key = id.clone();
    db.run(move |store| {
        let mut outcome = Err(GrantRefused::NotUpdated);
        store.update_session(&key, |session| {
            outcome = add_grant(session, request, current.as_ref());
        })?;
        Ok(outcome)
    })
    .await
}

// Why: Why the runtime's copy of a grant was not written.
#[derive(Debug, thiserror::Error)]
pub(crate) enum GrantRefused {
    #[error("the session was not updated")]
    NotUpdated,
    #[error(transparent)]
    Record(#[from] RecordError),
    #[error(transparent)]
    Exceeds(#[from] Exceeds),
    #[error("the grant could not be recorded")]
    Encode(#[from] serde_json::Error),
}

fn add_grant(
    session: &mut Session,
    request: WidenPolicyRequest,
    current: Option<&InstanceSandboxCeiling>,
) -> Result<SandboxRecord, GrantRefused> {
    let mut stored = record::sandbox(session)?;
    if let Some(ceiling) = current {
        ceiling.admits(&request.widening)?;
    }
    if !stored
        .granted
        .iter()
        .any(|granted| granted.widening == request.widening)
    {
        stored.granted.push(request);
    }
    let value = serde_json::to_value(&stored)?;
    session.metadata.insert(SANDBOX.to_owned(), value);
    Ok(stored)
}

// Why: Where a session that is being started or forked is placed, decided
// against the store's live writers in the transaction that writes it.
pub(super) struct Placement {
    pub(super) mode: ExecutionMode,
    pub(super) requested: Option<WorkspaceIsolation>,
    pub(super) writes: bool,
    pub(super) is_repository: bool,
    pub(super) repository: PathBuf,
}

impl Placement {
    // Why: Whether the session needs its own working copy. A confined session
    // never gets one made by an unconfined engine.
    pub(super) fn own_copy(&self, live: &[Session]) -> Result<bool, EngineError> {
        let writing = live_writers(live, &self.repository, None);
        let isolation =
            required_isolation(self.requested, self.writes, self.is_repository, &writing)?;
        let own = isolation == WorkspaceIsolation::Worktree;
        if own && self.mode != ExecutionMode::Unrestricted {
            return Err(EngineError::Unconfined {
                mode: self.mode,
                reason: ConfinementRefused::WorkingCopy,
            });
        }
        Ok(own)
    }
}

// Why: The live writing sessions of a repository: every live root session not
// refused whose slot is in the repository's own directory and whose holder
// has not stopped.
pub(super) fn live_writers(
    live: &[Session],
    repository: &Path,
    except: Option<&SessionId>,
) -> Vec<SessionId> {
    live.iter()
        .filter(|session| Some(&session.id) != except)
        .filter(|session| !session.metadata.contains_key(REFUSED))
        .filter(|session| record::writer(session).as_deref() == Some(repository))
        .filter(|session| record::holder(session).is_none_or(holder::alive))
        .map(|session| session.id.clone())
        .collect()
}

// Why: A writing root session re-enters the second-writer rule at every
// prompt: its slot moves with its directory, a slot released because its
// holder stopped or the session was archived is taken again only when no
// other live writer holds the repository, and an isolated session never
// leaves its own working copy.
pub(crate) async fn claim(
    inner: &Arc<Inner>,
    session: &Session,
    directory: &Path,
) -> Result<(), EngineError> {
    if session.parent_id.is_some() {
        return Ok(());
    }
    let isolation = record::isolation(session)?;
    if let SessionIsolation::WorkingCopy { path, .. } = &isolation {
        if directory.starts_with(path) {
            return Ok(());
        }
        return Err(EngineError::UnexpectedWorkingCopy {
            path: directory.to_path_buf(),
        });
    }
    if !record::writes(session) {
        return Ok(());
    }
    let config = inner.config(directory).await?;
    let is_repository = config.worktree.git_dir.is_some();
    let root = config.worktree.root.clone();
    let follow = slots::follow(record::mode(session)?, &session.id, &root)?;
    let ticket = match follow {
        slots::Follow::Taken(ticket) => Some(ticket),
        slots::Follow::Held | slots::Follow::Others => None,
    };
    let unheld = matches!(follow, slots::Follow::Others);
    let repository = isolate::repository(&config).await;
    let slot = serde_json::to_value(&repository).map_err(StoreError::from)?;
    let token = inner.holder_token();
    let id = session.id.clone();
    let claimed = inner
        .db
        .run(move |store| {
            store.update_session_with(&id, |me, live| {
                let others = live_writers(live, &repository, Some(&me.id));
                if let Some(active) = others.first().cloned() {
                    return Err(if is_repository {
                        IsolationRefused::SharedWhileWriting { active }
                    } else {
                        IsolationRefused::SecondWriterOutsideRepository { active }
                    });
                }
                if unheld {
                    return Err(IsolationRefused::HeldElsewhere { root });
                }
                let moved = record::writer(me).as_deref() != Some(repository.as_path());
                let rehold = record::holder(me) != token.as_deref();
                if !moved && !rehold {
                    return Ok(false);
                }
                me.metadata.insert(WRITER.to_owned(), slot);
                if let Some(token) = &token {
                    me.metadata
                        .insert(HOLDER.to_owned(), Value::String(token.clone()));
                }
                Ok(true)
            })
        })
        .await;
    match claimed {
        Ok(Ok(_)) => {},
        Ok(Err(refused)) => {
            slots::settle(ticket, None);
            return Err(refused.into());
        },
        Err(error) => {
            slots::settle(ticket, None);
            return Err(error);
        },
    }
    if let Some(ticket) = ticket {
        slots::moved(ticket, &session.id);
    }
    Ok(())
}
