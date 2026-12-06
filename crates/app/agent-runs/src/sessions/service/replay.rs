//! Replaying a session's artifacts to a reader that opens it fresh, after
//! the open snapshot and at its cursor.
//!
//! One `artifact_updated` is sent per artifact the log holds up to the
//! snapshot's cursor, so a reader that joins late holds each body a reader
//! already following the session was sent.
//!
//! Each artifact replays its newest version, the event carrying its body
//! preferred over the body-less reference of the same version. At most
//! [`ARTIFACT_REPLAY_LIMIT`] artifacts replay, the most recently updated,
//! found among the last [`ARTIFACT_REPLAY_SCAN`] artifact events.
//!
//! A logged event whose body encodes to more than
//! `ARTIFACT_BODY_CAP_BYTES` is never replayed, whoever wrote it, so the
//! body-less reference of that version replays in its place.
//!
//! Every replayed event is projected with the session's redaction, as a
//! streamed one is.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::{ArtifactId, ContextId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::{
    ARTIFACT_BODY_CAP_BYTES, ClientSessionEvent, SessionCursor, SessionCustomEvent, SessionEvent,
    SessionEventName,
};

use super::super::error::SessionsResult;
use super::SessionService;
use super::convert::{position, turn_of};

pub const ARTIFACT_REPLAY_LIMIT: usize = 32;
pub const ARTIFACT_REPLAY_SCAN: i64 = 512;

struct Replayed {
    version: u32,
    bodied: bool,
    raw: SessionEvent,
}

fn artifact_of(event: &AgUiEvent) -> Option<(ArtifactId, u32, bool)> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    let custom = serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()?;
    let SessionCustomEvent::ArtifactUpdated(artifact) = custom else {
        return None;
    };
    let bodied = match artifact.body.as_ref() {
        None => false,
        Some(body) => {
            let within = serde_json::to_vec(body)
                .is_ok_and(|encoded| encoded.len() <= ARTIFACT_BODY_CAP_BYTES);
            if !within {
                return None;
            }
            true
        },
    };
    Some((artifact.artifact_id, artifact.version, bodied))
}

impl SessionService {
    pub async fn artifact_replay(
        &self,
        context_id: &ContextId,
        through: SessionCursor,
    ) -> SessionsResult<Vec<ClientSessionEvent>> {
        let stored = self
            .repo
            .list_custom_events_through(
                context_id,
                SessionEventName::ArtifactUpdated.as_str(),
                position(through)?,
                ARTIFACT_REPLAY_SCAN,
            )
            .await?;
        let mut order: Vec<ArtifactId> = Vec::new();
        let mut chosen: HashMap<ArtifactId, Replayed> = HashMap::new();
        for row in stored {
            let event: AgUiEvent = serde_json::from_value(row.event)?;
            let Some((artifact_id, version, bodied)) = artifact_of(&event) else {
                continue;
            };
            let replaces = match chosen.get(&artifact_id) {
                None => order.len() < ARTIFACT_REPLAY_LIMIT,
                Some(held) => {
                    version > held.version || (version == held.version && bodied && !held.bodied)
                },
            };
            if !replaces {
                continue;
            }
            let replayed = Replayed {
                version,
                bodied,
                raw: SessionEvent {
                    seq: through,
                    turn: turn_of(row.turn),
                    event,
                },
            };
            if chosen.insert(artifact_id.clone(), replayed).is_none() {
                order.push(artifact_id);
            }
        }
        Ok(order
            .iter()
            .rev()
            .filter_map(|artifact_id| chosen.remove(artifact_id))
            .map(|replayed| ClientSessionEvent::project(replayed.raw, &self.redaction))
            .collect())
    }
}
