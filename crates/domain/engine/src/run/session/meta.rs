//! Engine bookkeeping kept in a session's metadata: which user messages were
//! steering messages, where the latest compaction's verbatim tail begins, the
//! effort level the last prompt chose, and the deferred tools the session has
//! loaded (names or wildcard patterns, in the order they were loaded; the list
//! only grows, so the tools it adds keep their place in every request).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::{MessageId, SessionId, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use systemprompt_models::session::Session;
use systemprompt_models::session::run::EffortLevel;

use crate::run::db::Db;
use crate::run::error::EngineError;

const STEERED: &str = "steered";
const COMPACTION: &str = "compaction";
const EFFORT: &str = "effort";
const ACTIVE_TOOLS: &str = "active_tools";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CompactionMark {
    pub(crate) message: MessageId,
    #[serde(default)]
    pub(crate) tail: Option<MessageId>,
}

pub(crate) fn steered(session: &Session) -> HashSet<MessageId> {
    session
        .metadata
        .get(STEERED)
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .filter_map(|id| MessageId::parse(id).ok())
                .collect()
        })
        .unwrap_or_default()
}

#[must_use]
pub fn effort(session: &Session) -> Option<EffortLevel> {
    session
        .metadata
        .get(EFFORT)
        .and_then(Value::as_str)
        .map(EffortLevel::new)
        .filter(|level| !level.is_default())
}

pub(crate) fn effort_changes(session: &Session, level: Option<&EffortLevel>) -> bool {
    level.is_some_and(|level| {
        let wanted = Some(level).filter(|level| !level.is_default());
        effort(session).as_ref() != wanted
    })
}

pub(crate) fn set_effort(session: &mut Session, level: Option<&EffortLevel>) {
    let Some(level) = level else {
        return;
    };
    if level.is_default() {
        session.metadata.remove(EFFORT);
    } else {
        session
            .metadata
            .insert(EFFORT.to_owned(), Value::String(level.as_str().to_owned()));
    }
}

pub(crate) fn active_tools(session: &Session) -> Vec<String> {
    session
        .metadata
        .get(ACTIVE_TOOLS)
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn add_active_tools(session: &mut Session, names: &[String]) {
    let list = session
        .metadata
        .entry(ACTIVE_TOOLS)
        .or_insert_with(|| Value::Array(Vec::new()));
    if !list.is_array() {
        *list = Value::Array(Vec::new());
    }
    let Value::Array(held) = list else {
        return;
    };
    for name in names.iter().map(|name| name.trim()) {
        if !name.is_empty() && !held.iter().any(|known| known.as_str() == Some(name)) {
            held.push(Value::String(name.to_owned()));
        }
    }
}

pub(crate) async fn activate_tools(
    db: &Db,
    session: &SessionId,
    names: Vec<String>,
) -> Result<(), EngineError> {
    let key = session.clone();
    db.run(move |store| store.update_session(&key, |session| add_active_tools(session, &names)))
        .await?;
    Ok(())
}

pub(crate) fn compaction(session: &Session) -> Option<CompactionMark> {
    let value = session.metadata.get(COMPACTION)?;
    match serde_json::from_value(value.clone()) {
        Ok(mark) => Some(mark),
        Err(error) => {
            tracing::warn!(session = %session.id, error = %error, "compaction mark is unreadable");
            None
        },
    }
}

pub(crate) async fn mark_steered(
    db: &Db,
    session: &SessionId,
    message: &MessageId,
) -> Result<(), EngineError> {
    let key = session.clone();
    let id = Value::String(message.to_string());
    db.run(move |store| {
        store.update_session(&key, |session| {
            let list = session
                .metadata
                .entry(STEERED)
                .or_insert_with(|| Value::Array(Vec::new()));
            match list {
                Value::Array(ids) => ids.push(id),
                other => *other = Value::Array(vec![id]),
            }
        })
    })
    .await?;
    Ok(())
}

pub(crate) async fn set_compaction(
    db: &Db,
    session: &SessionId,
    mark: &CompactionMark,
) -> Result<(), EngineError> {
    let key = session.clone();
    let value = serde_json::to_value(mark).map_err(StoreError::from)?;
    db.run(move |store| {
        store.update_session(&key, |session| {
            session.metadata.insert(COMPACTION.to_owned(), value);
        })
    })
    .await?;
    Ok(())
}
