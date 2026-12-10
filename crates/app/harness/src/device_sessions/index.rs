//! The index of the device's own sessions, restored at start: the rows of
//! each earlier session this device published (its root, the sessions below
//! it and their project), read from the instance, so the host lists them
//! before any is opened. Each restored root is marked index-only in the store
//! and its content is loaded from the record when it is first used
//! (`loader`). A root the store already holds is left as it is, and a root
//! with no record file gets one, so a later attach reuses its record.
//!
//! A device needs its instance for this (D56): when the index cannot be read
//! the host starts with no earlier sessions, says so in the log, and reads it
//! again at its next attach. What it publishes later is unaffected.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_engine::run::Engine;
use systemprompt_engine::run::publish::DynIngest;
use systemprompt_engine::store::{Change, SessionId};
use systemprompt_models::sessions::DeviceEngineSession;

use super::error::DeviceSessionError;
use super::records::{held_id, keep_id};
use crate::command::engine_changes::change_of;

pub(super) async fn restore_index(engine: &Engine, ingest: &DynIngest, records: &Path) -> bool {
    let index = match ingest.engine_index().await {
        Ok(index) => index,
        Err(error) => {
            tracing::warn!(
                %error,
                "the device's session index could not be read; earlier sessions are not listed"
            );
            return false;
        },
    };
    let mut restored: usize = 0;
    for entry in index.sessions {
        let context_id = entry.context_id.clone();
        match restore_one(engine, records, entry).await {
            Ok(true) => restored += 1,
            Ok(false) => {},
            Err(error) => {
                tracing::warn!(context = %context_id, %error, "an indexed session was not restored");
            },
        }
    }
    engine.reconcile().await;
    tracing::info!(
        restored,
        "the device's earlier sessions were listed from its instance"
    );
    true
}

fn root_of(changes: &[Change]) -> Option<SessionId> {
    changes.iter().find_map(|change| match change {
        Change::SessionCreated(session) | Change::SessionUpdated(session)
            if session.parent_id.is_none() =>
        {
            Some(session.id.clone())
        },
        _ => None,
    })
}

async fn restore_one(
    engine: &Engine,
    records: &Path,
    entry: DeviceEngineSession,
) -> Result<bool, DeviceSessionError> {
    let changes: Vec<Change> = entry
        .changes
        .into_iter()
        .filter_map(|payload| change_of(payload).ok())
        .collect();
    let Some(root) = root_of(&changes) else {
        return Ok(false);
    };
    let store = engine.store();
    if store.get_session(&root).ok().flatten().is_some() {
        return Ok(false);
    }
    store.restore(changes);
    store.mark_index_only(&root);
    if held_id(records, &root).await?.is_none() {
        keep_id(records, &root, &entry.context_id).await?;
    }
    Ok(true)
}
