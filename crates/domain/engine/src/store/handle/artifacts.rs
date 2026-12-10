//! Artifacts: creation, versioned updates, listings and removal. A write that
//! names a message also keeps that message's `artifact` part in step, so the
//! transcript and the working pane change in one write. An update whose base
//! version is not the stored one is refused with the current version.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::change::Change;
use crate::store::error::{Result, StoreError, dangling, not_found};
use crate::store::handle::Store;
use crate::store::handle::parts::write_part;
use crate::store::id::{MessageId, SessionId, now_ms};
use crate::store::state::State;
use systemprompt_models::session::{Artifact, ArtifactBody, ArtifactId, Part, PartBody};

/// A versioned replacement of an artifact's body, and of its title when
/// `title` is set.
///
/// `base_version` is the version the writer started from;
/// `message_id` is the message whose `artifact` part should show the result.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtifactEdit {
    pub base_version: u32,
    pub title: Option<String>,
    pub body: ArtifactBody,
    pub message_id: Option<MessageId>,
}

impl Store {
    pub fn create_artifact(
        &self,
        session_id: &SessionId,
        message_id: Option<&MessageId>,
        title: &str,
        body: ArtifactBody,
    ) -> Result<Artifact> {
        self.write(|state, changes| {
            state.require_session(session_id)?;
            ensure_message(state, message_id)?;
            let now = now_ms();
            let artifact = Artifact {
                id: ArtifactId::generate(),
                session_id: session_id.clone(),
                message_id: message_id.cloned(),
                title: title.to_owned(),
                version: 1,
                body,
                created: now,
                updated: now,
            };
            state.put_artifact(artifact.clone());
            changes.push(Change::ArtifactUpdated(artifact.clone()));
            if let Some(message_id) = message_id {
                self.show_artifact(state, changes, &artifact, message_id)?;
            }
            Ok(artifact)
        })
    }

    pub fn update_artifact(&self, id: &ArtifactId, edit: ArtifactEdit) -> Result<Artifact> {
        self.write(|state, changes| {
            let current = state
                .artifact(id)
                .cloned()
                .ok_or_else(|| not_found("artifact", id))?;
            if current.version != edit.base_version {
                return Err(StoreError::StaleArtifact {
                    id: id.to_string(),
                    base_version: edit.base_version,
                    current_version: current.version,
                });
            }
            ensure_message(state, edit.message_id.as_ref())?;
            let artifact = Artifact {
                title: edit.title.unwrap_or_else(|| current.title.clone()),
                version: current.version.saturating_add(1),
                body: edit.body,
                updated: now_ms(),
                ..current
            };
            state.put_artifact(artifact.clone());
            changes.push(Change::ArtifactUpdated(artifact.clone()));
            if let Some(message_id) = &edit.message_id {
                self.show_artifact(state, changes, &artifact, message_id)?;
            }
            Ok(artifact)
        })
    }

    pub fn get_artifact(&self, id: &ArtifactId) -> Result<Option<Artifact>> {
        self.read(|state| Ok(state.artifact(id).cloned()))
    }

    pub fn artifacts(&self, session_id: &SessionId) -> Result<Vec<Artifact>> {
        self.read(|state| {
            let mut held: Vec<Artifact> = state
                .artifacts
                .iter()
                .filter(|artifact| &artifact.session_id == session_id)
                .cloned()
                .collect();
            held.sort_by_key(|artifact| artifact.created);
            Ok(held)
        })
    }

    pub fn delete_artifact(&self, id: &ArtifactId) -> Result<bool> {
        self.write(|state, changes| {
            let Some(artifact) = state.remove_artifact(id) else {
                return Ok(false);
            };
            changes.push(Change::ArtifactRemoved {
                session_id: artifact.session_id,
                artifact_id: artifact.id,
            });
            Ok(true)
        })
    }

    fn show_artifact(
        &self,
        state: &mut State,
        changes: &mut Vec<Change>,
        artifact: &Artifact,
        message_id: &MessageId,
    ) -> Result<()> {
        let body = PartBody::Artifact {
            artifact_id: artifact.id.clone(),
            kind: artifact.kind(),
            title: artifact.title.clone(),
            version: artifact.version,
        };
        let shown = state.message_parts(message_id).into_iter().find(|part| {
            matches!(&part.body, PartBody::Artifact { artifact_id, .. } if artifact_id == &artifact.id)
        });
        let part = match shown.cloned() {
            Some(mut part) => {
                part.body = body;
                part
            },
            None => Part::new(
                self.ids(),
                artifact.session_id.clone(),
                message_id.clone(),
                body,
            ),
        };
        let stored = write_part(state, part, now_ms())?;
        changes.push(Change::PartUpdated(stored));
        Ok(())
    }
}

fn ensure_message(state: &State, message_id: Option<&MessageId>) -> Result<()> {
    match message_id {
        Some(id) if !state.messages.contains_key(id) => Err(dangling("message", id)),
        _ => Ok(()),
    }
}
