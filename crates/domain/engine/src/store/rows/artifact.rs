//! Rows of the `artifact` table.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rusqlite::{Connection, OptionalExtension, Params, Row, params};

use crate::store::error::{Result, StoreError};
use crate::store::id::{MessageId, SessionId, column, optional_column, optional_param, param};
use systemprompt_models::session::{Artifact, ArtifactId};

const ARTIFACT_COLUMNS: &str =
    "id, session_id, message_id, title, version, body, created_at, updated_at";

const UPSERT_ARTIFACT: &str = "INSERT INTO artifact (id, session_id, message_id, title, kind, \
       version, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
     ON CONFLICT(id) DO UPDATE SET title = excluded.title, kind = excluded.kind, \
       version = excluded.version, body = excluded.body, updated_at = excluded.updated_at";

struct ArtifactRow {
    id: String,
    session_id: SessionId,
    message_id: Option<MessageId>,
    title: String,
    version: i64,
    body: String,
    created_at: i64,
    updated_at: i64,
}

fn artifact_row(row: &Row<'_>) -> rusqlite::Result<ArtifactRow> {
    Ok(ArtifactRow {
        id: row.get(0)?,
        session_id: column(row, 1)?,
        message_id: optional_column(row, 2)?,
        title: row.get(3)?,
        version: row.get(4)?,
        body: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

impl ArtifactRow {
    fn decode(self) -> Result<Artifact> {
        let version = u32::try_from(self.version).map_err(|source| StoreError::OutOfRange {
            column: "artifact.version",
            value: self.version,
            source,
        })?;
        Ok(Artifact {
            id: ArtifactId::new(self.id),
            session_id: self.session_id,
            message_id: self.message_id,
            title: self.title,
            version,
            body: serde_json::from_str(&self.body)?,
            created: self.created_at,
            updated: self.updated_at,
        })
    }
}

pub(crate) fn query_artifacts(
    connection: &Connection,
    tail: &str,
    params: impl Params,
) -> Result<Vec<Artifact>> {
    let mut statement =
        connection.prepare(&format!("SELECT {ARTIFACT_COLUMNS} FROM artifact {tail}"))?;
    let rows = statement
        .query_map(params, artifact_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter().map(ArtifactRow::decode).collect()
}

pub(crate) fn load_artifact(connection: &Connection, id: &ArtifactId) -> Result<Option<Artifact>> {
    connection
        .query_row(
            &format!("SELECT {ARTIFACT_COLUMNS} FROM artifact WHERE id = ?1"),
            params![id.as_str()],
            artifact_row,
        )
        .optional()?
        .map(ArtifactRow::decode)
        .transpose()
}

pub(crate) fn write_artifact(connection: &Connection, artifact: &Artifact) -> Result<()> {
    connection.execute(
        UPSERT_ARTIFACT,
        params![
            artifact.id.as_str(),
            param(&artifact.session_id),
            optional_param(artifact.message_id.as_ref()),
            artifact.title,
            artifact.kind().as_str(),
            i64::from(artifact.version),
            serde_json::to_string(&artifact.body)?,
            artifact.created,
            artifact.updated,
        ],
    )?;
    Ok(())
}
