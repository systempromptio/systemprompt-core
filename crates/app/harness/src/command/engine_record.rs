//! The engine's committed changes as session log events: each change an
//! `engine_changed` custom event, and a baseline, the whole session restated
//! as changes with the first one flagged, so the record can rebuild the
//! session the engine holds. A streamed text delta is not recorded: the part
//! it grew is read from the store and recorded whole before the next change
//! that is not one of its deltas ([`Streamed`]), so a run of deltas costs
//! one event.
//!
//! The device's forward journals them; the `remote` role writes them as
//! `event` lines through a session [`EventWriter`]; a plain writer, a headless
//! `run`, writes none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{self, Write};

use chrono::Utc;
use systemprompt_engine::store::{Change, PartId, SessionId, Store, StoreError};
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::session::MessagePage;
use systemprompt_models::sessions::{EngineChangedPayload, RemoteRoleLine, SessionCustomEvent};

use crate::command::event::EventWriter;

#[derive(Debug, thiserror::Error)]
pub(crate) enum RecordError {
    #[error("the session could not be read from the store")]
    Store(#[from] StoreError),
    #[error("an engine change could not be encoded")]
    Encode(#[from] serde_json::Error),
}

#[derive(Debug, Default)]
pub(crate) struct Streamed {
    grown: Option<PartId>,
}

impl Streamed {
    pub(crate) const fn new() -> Self {
        Self { grown: None }
    }

    pub(crate) fn settles(&mut self, change: &Change) -> Option<PartId> {
        match change {
            Change::PartDelta { part_id, .. } => self
                .grown
                .replace(part_id.clone())
                .filter(|grown| grown != part_id),
            Change::PartUpdated(part) if self.grown.as_ref() == Some(&part.id) => {
                self.grown = None;
                None
            },
            _ => self.grown.take(),
        }
    }
}

pub(crate) fn settled(store: &Store, part: &PartId) -> Result<Option<Change>, StoreError> {
    Ok(store.get_part(part)?.map(Change::PartUpdated))
}

pub(crate) async fn settled_read(store: Store, part: PartId) -> Option<Change> {
    match tokio::task::spawn_blocking(move || settled(&store, &part)).await {
        Ok(Ok(whole)) => whole,
        Ok(Err(error)) => {
            tracing::warn!(%error, "a streamed part could not be read whole");
            None
        },
        Err(error) => {
            tracing::warn!(%error, "the read of a streamed part did not finish");
            None
        },
    }
}

pub(crate) async fn baseline_read(store: Store, session: SessionId) -> Vec<AgUiEvent> {
    match tokio::task::spawn_blocking(move || baseline(&store, &session)).await {
        Ok(Ok(events)) => events,
        Ok(Err(error)) => {
            tracing::warn!(%error, "the session baseline could not be read");
            Vec::new()
        },
        Err(error) => {
            tracing::warn!(%error, "the session baseline read did not finish");
            Vec::new()
        },
    }
}

pub(crate) fn changed_event(
    change: &Change,
    baseline: bool,
) -> Result<AgUiEvent, serde_json::Error> {
    let custom = SessionCustomEvent::EngineChanged(EngineChangedPayload {
        change: Some(serde_json::to_value(change)?),
        baseline,
    });
    let payload: GenericCustomPayload = serde_json::from_value(serde_json::to_value(&custom)?)?;
    Ok(AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(payload)),
    })
}

pub(crate) fn baseline_changes(
    store: &Store,
    session: &SessionId,
) -> Result<Vec<Change>, StoreError> {
    let Some(row) = store.get_session(session)? else {
        return Ok(Vec::new());
    };
    let mut changes = Vec::new();
    if let Some(project) = store.get_project(&row.project_id)? {
        changes.push(Change::ProjectUpdated(project));
    }
    changes.push(Change::SessionUpdated(Box::new(row)));
    for entry in store.messages(session, &MessagePage::all())? {
        changes.push(Change::MessageUpdated(entry.message));
        changes.extend(entry.parts.into_iter().map(Change::PartUpdated));
    }
    changes.push(Change::TodosUpdated {
        session_id: session.clone(),
        todos: store.todos(session)?,
    });
    changes.extend(
        store
            .artifacts(session)?
            .into_iter()
            .map(Change::ArtifactUpdated),
    );
    Ok(changes)
}

pub(crate) fn baseline(store: &Store, session: &SessionId) -> Result<Vec<AgUiEvent>, RecordError> {
    baseline_changes(store, session)?
        .iter()
        .enumerate()
        .map(|(index, change)| changed_event(change, index == 0).map_err(RecordError::from))
        .collect()
}

pub(crate) fn write_change<W: Write>(
    out: &mut EventWriter<W>,
    store: &Store,
    session: &SessionId,
    change: &Change,
) -> io::Result<()> {
    if !out.is_session() || change.session_id() != Some(session) {
        return Ok(());
    }
    if let Some(part) = out.streamed.settles(change) {
        match settled(store, &part) {
            Ok(Some(whole)) => write_event(out, &whole)?,
            Ok(None) => {},
            Err(error) => {
                tracing::warn!(%session, %part, %error, "a streamed part could not be read whole");
            },
        }
    }
    if change.is_recorded() {
        write_event(out, change)?;
    }
    Ok(())
}

fn write_event<W: Write>(out: &mut EventWriter<W>, change: &Change) -> io::Result<()> {
    let event = changed_event(change, false).map_err(io::Error::other)?;
    out.emit_line(&RemoteRoleLine::Event { event })
}

pub(crate) fn write_baseline<W: Write>(
    out: &mut EventWriter<W>,
    store: &Store,
    session: &SessionId,
) -> io::Result<()> {
    if !out.is_session() {
        return Ok(());
    }
    let events = match baseline(store, session) {
        Ok(events) => events,
        Err(error) => {
            tracing::warn!(%session, %error, "the session baseline could not be read");
            return Ok(());
        },
    };
    for event in events {
        out.emit_line(&RemoteRoleLine::Event { event })?;
    }
    Ok(())
}
