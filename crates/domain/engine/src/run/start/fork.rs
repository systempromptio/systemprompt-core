//! Forking a session: a new root session holding a copy of its history,
//! placed as a new session is.
//!
//! A fork keeps its source's mode, so a fork of a confined session is
//! confined, but nothing of where its source runs: it gets a new sandbox
//! context with no grants (a widening approved for one session never applies
//! to another), none of its source's writer slot, and is placed as a start
//! is: it takes the registry slot of the repository its source opened first,
//! then the second-writer rule decides, so a fork recorded as a writer holds
//! that root's slot. A fork of a session in its own working
//! copy starts from that repository, not inside the source's copy; when it
//! needs a copy of its own, an unconfined fork gets one and a confined fork
//! is refused, as a confined start is. The placement is decided and the fork
//! written in one store write transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::environment::ExecutionMode;
use crate::run::governor::SessionEvent;
use crate::store::{MessageId, SessionId};
use serde_json::Value;
use systemprompt_identifiers::ContextId;
use systemprompt_models::session::Session;
use systemprompt_models::sessions::SessionIsolation;

use super::record::{self, HOLDER, ISOLATION, SANDBOX, WRITER};
use super::{ConfinementRefused, isolate, own_copy_for, persist, slots};
use crate::run::error::EngineError;
use crate::run::inner::Inner;

pub(crate) async fn fork(
    inner: &Arc<Inner>,
    id: &SessionId,
    before: Option<&MessageId>,
) -> Result<Session, EngineError> {
    let source = inner.session(id).await?;
    let mode = record::mode(&source)?;
    if mode == ExecutionMode::Remote {
        return Err(EngineError::Unconfined {
            mode,
            reason: ConfinementRefused::RemoteRole,
        });
    }
    let isolation = record::isolation(&source)?;
    let writes =
        record::writes(&source) || matches!(isolation, SessionIsolation::WorkingCopy { .. });
    let directory = match &isolation {
        SessionIsolation::WorkingCopy {
            path, repository, ..
        } => source
            .directory
            .strip_prefix(path)
            .map_or_else(|_| repository.clone(), |inside| repository.join(inside)),
        SessionIsolation::None | SessionIsolation::Pending => source.directory.clone(),
    };
    let config = inner.config(&directory).await?;
    let is_repository = config.worktree.git_dir.is_some();
    let (requested, ticket) =
        slots::placed((mode, writes, is_repository), &config.worktree.root, None)?;
    let placement = persist::Placement {
        mode,
        requested,
        writes,
        is_repository,
        repository: isolate::repository(&config).await,
    };
    let holder = inner.holder_token();
    let starting = inner.starting.lock().await;
    let (key, cut, placed) = (id.clone(), before.cloned(), directory.clone());
    let forked = inner
        .db
        .run(move |store| {
            store.fork_session_with(&key, cut.as_ref(), |fork, live| {
                let own_copy = placement.own_copy(live)?;
                fork.directory = placed;
                replace(fork, own_copy)?;
                if let Some(token) = holder {
                    fork.metadata
                        .insert(HOLDER.to_owned(), Value::String(token));
                }
                if writes && !own_copy {
                    let slot = serde_json::to_value(&placement.repository).map_err(|error| {
                        EngineError::from(crate::store::StoreError::from(error))
                    })?;
                    fork.metadata.insert(WRITER.to_owned(), slot);
                }
                Ok::<bool, EngineError>(own_copy)
            })
        })
        .await
        .and_then(|forked| forked);
    drop(starting);
    let (created, own_copy) = settled(forked, ticket)?;
    inner.governed.session_event(&SessionEvent::Created {
        session_id: created.id.clone(),
        parent_id: None,
        directory: created.directory.clone(),
    });
    if !own_copy {
        return Ok(created);
    }
    own_copy_for(inner, &created, &directory, None).await
}

// Why: Gives the fork the registry slot taken for it when it became the
// writer, and releases the slot otherwise.
fn settled(
    forked: Result<(Session, bool), EngineError>,
    ticket: Option<u64>,
) -> Result<(Session, bool), EngineError> {
    let placed = forked.inspect_err(|_| slots::settle(ticket, None))?;
    slots::settle(ticket, (!placed.1).then_some(&placed.0.id));
    Ok(placed)
}

// Why: What a fork must not carry from its source: the writer slot and its
// holder, the working copy, and the source's sandbox context and grants.
fn replace(fork: &mut Session, own_copy: bool) -> Result<(), EngineError> {
    fork.metadata.remove(WRITER);
    fork.metadata.remove(HOLDER);
    let isolation = if own_copy {
        SessionIsolation::Pending
    } else {
        SessionIsolation::None
    };
    let isolation = serde_json::to_value(&isolation).map_err(crate::store::StoreError::from)?;
    fork.metadata.insert(ISOLATION.to_owned(), isolation);
    if fork.metadata.contains_key(SANDBOX) {
        let mut copy = record::sandbox(fork)?;
        copy.context_id = ContextId::generate();
        copy.granted.clear();
        let copy = serde_json::to_value(&copy).map_err(crate::store::StoreError::from)?;
        fork.metadata.insert(SANDBOX.to_owned(), copy);
    }
    Ok(())
}
