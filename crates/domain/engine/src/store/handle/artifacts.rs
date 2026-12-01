//! Artifacts: creation, versioned updates, listings and removal. A write that
//! names a message also keeps that message's `artifact` part in step, so the
//! transcript and the working pane change in one transaction. An update whose
//! base version is not the stored one is refused with the current version.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rusqlite::{Connection, OptionalExtension, params};

use crate::store::change::Change;
use crate::store::error::{Result, StoreError, not_found};
use crate::store::handle::Store;
use crate::store::id::{MessageId, PartId, SessionId, column, now_ms, param};
use crate::store::model::{Artifact, ArtifactBody, ArtifactId, Part, PartBody};
use crate::store::rows::{
    load_artifact, load_part, load_session, query_artifacts, write_artifact, write_part,
};

const ARTIFACT_PART: &str = "SELECT id FROM part WHERE message_id = ?1 AND kind = ?2 \
     AND json_extract(payload, '$.artifact_id') = ?3 ORDER BY ordinal LIMIT 1";

/// A versioned replacement of an artifact's body, and of its title when
/// `title` is set. `base_version` is the version the writer started from;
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
        self.write(|transaction, changes| {
            if load_session(transaction, session_id)?.is_none() {
                return Err(not_found("session", session_id));
            }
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
            write_artifact(transaction, &artifact)?;
            changes.push(Change::ArtifactUpdated(artifact.clone()));
            if let Some(message_id) = message_id {
                self.show_artifact(transaction, changes, &artifact, message_id)?;
            }
            Ok(artifact)
        })
    }

    pub fn update_artifact(&self, id: &ArtifactId, edit: ArtifactEdit) -> Result<Artifact> {
        self.write(|transaction, changes| {
            let current =
                load_artifact(transaction, id)?.ok_or_else(|| not_found("artifact", id))?;
            if current.version != edit.base_version {
                return Err(StoreError::StaleArtifact {
                    id: id.to_string(),
                    base_version: edit.base_version,
                    current_version: current.version,
                });
            }
            let artifact = Artifact {
                title: edit.title.unwrap_or_else(|| current.title.clone()),
                version: current.version.saturating_add(1),
                body: edit.body,
                updated: now_ms(),
                ..current
            };
            write_artifact(transaction, &artifact)?;
            changes.push(Change::ArtifactUpdated(artifact.clone()));
            if let Some(message_id) = &edit.message_id {
                self.show_artifact(transaction, changes, &artifact, message_id)?;
            }
            Ok(artifact)
        })
    }

    pub fn get_artifact(&self, id: &ArtifactId) -> Result<Option<Artifact>> {
        self.read(|connection| load_artifact(connection, id))
    }

    pub fn artifacts(&self, session_id: &SessionId) -> Result<Vec<Artifact>> {
        self.read(|connection| {
            query_artifacts(
                connection,
                "WHERE session_id = ?1 ORDER BY created_at, id",
                params![param(session_id)],
            )
        })
    }

    pub fn delete_artifact(&self, id: &ArtifactId) -> Result<bool> {
        self.write(|transaction, changes| {
            let Some(artifact) = load_artifact(transaction, id)? else {
                return Ok(false);
            };
            transaction.execute("DELETE FROM artifact WHERE id = ?1", params![id.as_str()])?;
            changes.push(Change::ArtifactRemoved {
                session_id: artifact.session_id,
                artifact_id: artifact.id,
            });
            Ok(true)
        })
    }

    fn show_artifact(
        &self,
        connection: &Connection,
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
        let part = match artifact_part(connection, message_id, &artifact.id)? {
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
        write_part(connection, &part, now_ms())?;
        let stored = load_part(connection, &part.id)?.ok_or_else(|| not_found("part", &part.id))?;
        changes.push(Change::PartUpdated(stored));
        Ok(())
    }
}

fn artifact_part(
    connection: &Connection,
    message_id: &MessageId,
    artifact_id: &ArtifactId,
) -> Result<Option<Part>> {
    let found: Option<PartId> = connection
        .query_row(
            ARTIFACT_PART,
            params![param(message_id), PartBody::ARTIFACT, artifact_id.as_str()],
            |row| column::<PartId>(row, 0),
        )
        .optional()?;
    match found {
        Some(id) => load_part(connection, &id),
        None => Ok(None),
    }
}
