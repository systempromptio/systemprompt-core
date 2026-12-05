//! Core [`FileRepository`] type and its primary file-row queries.
//!
//! Defines the repository over the `files` table — insert/upsert, lookup by id
//! or path, listing, soft handling, metadata updates, and path search — and
//! re-exports the [`InsertFileRequest`] builder and [`FileStats`] aggregate.
//! The AI-image queries live in a sibling module; `linked` serves the stored
//! files the content member's links name.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod linked;
mod request;
mod stats;

pub use request::InsertFileRequest;
pub use stats::FileStats;

use std::sync::Arc;

use chrono::Utc;
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{ContextId, FileId, SessionId, TraceId, UserId};

use crate::error::{FilesResult, parse_file_uuid};
use crate::models::{File, FileMetadata, FileRow};

#[derive(Debug, Clone)]
pub struct FileRepository {
    pub(crate) pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
}

impl FileRepository {
    pub fn new(db: &DbPool) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        Self { pool, write_pool }
    }

    pub async fn insert(&self, request: InsertFileRequest) -> FilesResult<FileId> {
        let id_uuid = parse_file_uuid(&request.id)?;
        let now = Utc::now();

        sqlx::query_as!(
            FileRow,
            r#"
            INSERT INTO files (id, path, public_url, mime_type, size_bytes, ai_content, metadata, user_id, session_id, trace_id, context_id, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)
            ON CONFLICT (path) DO UPDATE SET
                public_url = EXCLUDED.public_url,
                mime_type = EXCLUDED.mime_type,
                size_bytes = EXCLUDED.size_bytes,
                ai_content = EXCLUDED.ai_content,
                metadata = EXCLUDED.metadata,
                updated_at = EXCLUDED.updated_at
            RETURNING id, path, public_url, mime_type, size_bytes, ai_content, metadata as "metadata: sqlx::types::Json<FileMetadata>", user_id as "user_id: UserId", session_id as "session_id: SessionId", trace_id as "trace_id: TraceId", context_id as "context_id: ContextId", created_at, updated_at, deleted_at
            "#,
            id_uuid,
            request.path,
            request.public_url,
            request.mime_type,
            request.size_bytes,
            request.ai_content,
            sqlx::types::Json(&request.metadata) as _,
            request.user_id as _,
            request.session_id as _,
            request.trace_id as _,
            request.context_id as _,
            now
        )
        .fetch_one(&*self.write_pool)
        .await?;

        Ok(request.id)
    }

    pub async fn insert_file(&self, file: &File) -> FilesResult<FileId> {
        let file_id = file.id.clone();

        let mut request = InsertFileRequest::new(
            file_id.clone(),
            file.path.clone(),
            file.public_url.clone(),
            file.mime_type.clone(),
        )
        .with_ai_content(file.ai_content)
        .with_metadata(file.metadata.0.clone());

        if let Some(size) = file.size_bytes {
            request = request.with_size(size);
        }

        if let Some(ref user_id) = file.user_id {
            request = request.with_user_id(user_id.clone());
        }

        if let Some(ref session_id) = file.session_id {
            request = request.with_session_id(session_id.clone());
        }

        if let Some(ref trace_id) = file.trace_id {
            request = request.with_trace_id(trace_id.clone());
        }

        if let Some(ref context_id) = file.context_id {
            request = request.with_context_id(context_id.clone());
        }

        self.insert(request).await
    }

    pub async fn find_by_id(&self, id: &FileId) -> FilesResult<Option<File>> {
        let id_uuid = parse_file_uuid(id)?;

        let result = sqlx::query_as!(
            FileRow,
            r#"
            SELECT id, path, public_url, mime_type, size_bytes, ai_content, metadata as "metadata: sqlx::types::Json<FileMetadata>", user_id as "user_id: UserId", session_id as "session_id: SessionId", trace_id as "trace_id: TraceId", context_id as "context_id: ContextId", created_at, updated_at, deleted_at
            FROM files
            WHERE id = $1 AND deleted_at IS NULL
            "#,
            id_uuid
        )
        .fetch_optional(&*self.pool)
        .await?;

        Ok(result.map(File::from))
    }

    pub async fn find_by_path(&self, path: &str) -> FilesResult<Option<File>> {
        let result = sqlx::query_as!(
            FileRow,
            r#"
            SELECT id, path, public_url, mime_type, size_bytes, ai_content, metadata as "metadata: sqlx::types::Json<FileMetadata>", user_id as "user_id: UserId", session_id as "session_id: SessionId", trace_id as "trace_id: TraceId", context_id as "context_id: ContextId", created_at, updated_at, deleted_at
            FROM files
            WHERE path = $1 AND deleted_at IS NULL
            "#,
            path
        )
        .fetch_optional(&*self.pool)
        .await?;

        Ok(result.map(File::from))
    }

    pub async fn list_by_user(
        &self,
        user_id: &UserId,
        limit: i64,
        offset: i64,
    ) -> FilesResult<Vec<File>> {
        let result = sqlx::query_as!(
            FileRow,
            r#"
            SELECT id, path, public_url, mime_type, size_bytes, ai_content, metadata as "metadata: sqlx::types::Json<FileMetadata>", user_id as "user_id: UserId", session_id as "session_id: SessionId", trace_id as "trace_id: TraceId", context_id as "context_id: ContextId", created_at, updated_at, deleted_at
            FROM files
            WHERE user_id = $1 AND deleted_at IS NULL
            ORDER BY created_at DESC
            LIMIT $2 OFFSET $3
            "#,
            user_id as _,
            limit,
            offset
        )
        .fetch_all(&*self.pool)
        .await?;

        Ok(result.into_iter().map(File::from).collect())
    }

    pub(crate) async fn list_all(&self, limit: i64, offset: i64) -> FilesResult<Vec<File>> {
        let result = sqlx::query_as!(
            FileRow,
            r#"
            SELECT id, path, public_url, mime_type, size_bytes, ai_content, metadata as "metadata: sqlx::types::Json<FileMetadata>", user_id as "user_id: UserId", session_id as "session_id: SessionId", trace_id as "trace_id: TraceId", context_id as "context_id: ContextId", created_at, updated_at, deleted_at
            FROM files
            WHERE deleted_at IS NULL
            ORDER BY created_at DESC
            LIMIT $1 OFFSET $2
            "#,
            limit,
            offset
        )
        .fetch_all(&*self.pool)
        .await?;

        Ok(result.into_iter().map(File::from).collect())
    }

    pub async fn delete(&self, id: &FileId) -> FilesResult<()> {
        let id_uuid = parse_file_uuid(id)?;

        sqlx::query!(
            r#"
            DELETE FROM files
            WHERE id = $1
            "#,
            id_uuid
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(())
    }

    pub async fn update_metadata(&self, id: &FileId, metadata: &FileMetadata) -> FilesResult<()> {
        let id_uuid = parse_file_uuid(id)?;
        let now = Utc::now();

        sqlx::query!(
            r#"
            UPDATE files
            SET metadata = $1, updated_at = $2
            WHERE id = $3
            "#,
            sqlx::types::Json(metadata) as _,
            now,
            id_uuid
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(())
    }

    pub(crate) async fn search_by_path(&self, query: &str, limit: i64) -> FilesResult<Vec<File>> {
        let pattern = format!("%{query}%");
        let result = sqlx::query_as!(
            FileRow,
            r#"
            SELECT id, path, public_url, mime_type, size_bytes, ai_content, metadata as "metadata: sqlx::types::Json<FileMetadata>",
                   user_id as "user_id: UserId", session_id as "session_id: SessionId",
                   trace_id as "trace_id: TraceId", context_id as "context_id: ContextId",
                   created_at, updated_at, deleted_at
            FROM files
            WHERE path ILIKE $1 AND deleted_at IS NULL
            ORDER BY created_at DESC
            LIMIT $2
            "#,
            pattern,
            limit
        )
        .fetch_all(&*self.pool)
        .await?;

        Ok(result.into_iter().map(File::from).collect())
    }
}
