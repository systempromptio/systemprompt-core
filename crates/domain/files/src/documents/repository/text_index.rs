//! [`DocumentTextIndexRepository`]: the per-head full-text index and a
//! visibility-filtered search over it.
//!
//! The index is written after a revision lands, so two heads in quick
//! succession can finish extracting out of order. A write is applied only
//! while its revision is still the document's head, so the slower, older
//! write never replaces the newer text.
//!
//! A row records the text-search configuration its vector was built with,
//! and a search reads only rows built with the configuration it parses with.
//!
//! A search parses the query as a web search (quoted phrases, `-` exclusions,
//! `or`) and requires every term. When no document the caller can see
//! carries every term, the same statement answers with the any-word form
//! instead, ranked by cover density. Trash, folder deletion and grant
//! visibility are applied in the statement, before the form is decided and
//! before `LIMIT`, and each hit is returned with its document row.
//!
//! The cost is bounded. The query text is cut to [`SEARCH_QUERY_MAX_CHARS`]
//! characters and the any-word form to 32 positive terms and 32 exclusions.
//! Trash, folder deletion and grant visibility are applied to every matching
//! row first; the visible rows are then ranked (rows carrying every term
//! first, then by cover density over the any-word form, then by document id)
//! and at most [`SEARCH_CANDIDATES`] of them are kept. Rows the caller cannot
//! see are never counted, so they decide nothing. Because rows carrying every
//! term rank first, the cut keeps one whenever the caller can see one, and
//! the form is the one the whole visible set gives; above the cut, the
//! answer is drawn from the 2,000 best-ranked visible rows. The candidate set
//! does not depend on the page, so every page of one query uses the same
//! form. The statement runs in its own transaction under a statement timeout
//! of [`SEARCH_TIMEOUT_MS`]; a search that would run longer fails with
//! SQLSTATE 57014, which the service answers as a search too broad to run.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{
    DocumentFolderId, DocumentId, DocumentRevisionId, DocumentTemplateId, UserId,
};

use super::Pools;
use super::documents::DocumentRow;
use super::rows::RepoResult;
use super::text_query::AnyWordForm;
use crate::documents::models::{Document, DocumentSearchHit, SubjectPairs};

pub const SEARCH_CANDIDATES: i64 = 2000;
pub const SEARCH_QUERY_MAX_CHARS: usize = 256;
pub const SEARCH_TIMEOUT_MS: u32 = 2000;

#[derive(Debug, Clone)]
pub struct DocumentTextIndexRepository {
    pub(super) pools: Pools,
}

impl DocumentTextIndexRepository {
    pub fn new(db: &DbPool) -> Self {
        Self {
            pools: Pools::new(db),
        }
    }

    pub async fn upsert(
        &self,
        document_id: &DocumentId,
        revision_id: &DocumentRevisionId,
        text: &str,
        text_config: &str,
    ) -> RepoResult<()> {
        sqlx::query!(
            "INSERT INTO document_text_index (document_id, revision_id, plain_text, body, text_config)
             SELECT d.id, d.head_revision_id, $3, to_tsvector($4::text::regconfig, $3), $4
             FROM documents d
             WHERE d.id = $1::text::uuid AND d.head_revision_id = $2::text::uuid
             ON CONFLICT (document_id) DO UPDATE
                 SET revision_id = EXCLUDED.revision_id,
                     plain_text = EXCLUDED.plain_text,
                     body = EXCLUDED.body,
                     text_config = EXCLUDED.text_config,
                     updated_at = now()
                 WHERE EXISTS (
                     SELECT 1 FROM documents d
                     WHERE d.id = EXCLUDED.document_id
                       AND d.head_revision_id = EXCLUDED.revision_id)",
            document_id as _,
            revision_id as _,
            text,
            text_config,
        )
        .execute(&*self.pools.write)
        .await?;
        Ok(())
    }

    pub async fn search(
        &self,
        query: SearchQuery<'_>,
        subjects: &SubjectPairs,
        owner: &UserId,
        page: SearchPage,
    ) -> RepoResult<Vec<(Document, DocumentSearchHit)>> {
        let text: String = query.text.chars().take(SEARCH_QUERY_MAX_CHARS).collect();
        let form = AnyWordForm::of(&text);
        if form.any.is_empty() {
            return Ok(Vec::new());
        }
        let args = SearchArgs {
            text: &text,
            text_config: query.text_config,
            form: &form,
            subjects,
            owner,
            page,
        };
        let mut tx = self.pools.authz().begin().await?;
        sqlx::query_scalar!(
            r#"SELECT set_config('statement_timeout', $1, true) AS "set!""#,
            format!("{SEARCH_TIMEOUT_MS}ms"),
        )
        .fetch_one(&mut *tx)
        .await?;
        let rows = Self::search_rows(&mut tx, args).await?;
        tx.commit().await?;
        rows.into_iter().map(SearchRow::split).collect()
    }

    async fn search_rows(
        tx: &mut sqlx::PgConnection,
        a: SearchArgs<'_>,
    ) -> RepoResult<Vec<SearchRow>> {
        Ok(sqlx::query_as!(
            SearchRow,
            r#"WITH q AS (
                   SELECT websearch_to_tsquery($7::text::regconfig, $1) AS every_term,
                          websearch_to_tsquery($7::text::regconfig, $8)
                              && websearch_to_tsquery($7::text::regconfig, $9) AS any_term
               ),
               visible AS (
                   SELECT d.id, d.folder_id, d.name, d.format, d.mime_type, d.head_revision_id,
                          d.template_id, d.owner_user_id, d.created_by, d.created_at,
                          d.updated_at, d.deleted_at, d.trashed_by,
                          t.revision_id, t.plain_text, t.body
                   FROM document_text_index t
                   CROSS JOIN q
                   JOIN documents d ON d.id = t.document_id AND d.deleted_at IS NULL
                   LEFT JOIN document_folders f ON f.id = d.folder_id
                   WHERE t.text_config = $7::text
                     AND (t.body @@ q.every_term OR t.body @@ q.any_term)
                     AND (d.folder_id IS NULL OR f.deleted_at IS NULL)
                     AND (d.owner_user_id = $2 OR EXISTS (
                         SELECT 1 FROM document_grants g
                         WHERE (g.document_id = d.id OR g.folder_id = ANY(document_folder_grant_chain(f.id)))
                           AND (g.subject_kind, g.subject_value) IN (
                               SELECT * FROM UNNEST($3::text[], $4::text[]))
                           AND (g.valid_until IS NULL OR g.valid_until > now())))
                   ORDER BY (t.body @@ q.every_term) DESC, ts_rank_cd(t.body, q.any_term) DESC,
                            t.document_id
                   LIMIT $10
               ),
               form AS (
                   SELECT EXISTS (SELECT 1 FROM visible v, q WHERE v.body @@ q.every_term) AS strict
               )
               SELECT v.id::text AS "id!: DocumentId", v.folder_id::text AS "folder_id: DocumentFolderId",
                      v.name AS "name!", v.format AS "format!", v.mime_type AS "mime_type!",
                      v.head_revision_id::text AS "head_revision_id: DocumentRevisionId",
                      v.template_id AS "template_id: DocumentTemplateId",
                      v.owner_user_id AS "owner_user_id!: UserId", v.created_by AS "created_by!: UserId",
                      v.created_at AS "created_at!", v.updated_at AS "updated_at!",
                      v.deleted_at AS trashed_at, v.trashed_by AS "trashed_by: UserId",
                      v.revision_id::text AS "revision_id!: DocumentRevisionId",
                      ts_headline($7::text::regconfig, v.plain_text,
                          CASE WHEN form.strict THEN q.every_term ELSE q.any_term END) AS "snippet!"
               FROM visible v CROSS JOIN q CROSS JOIN form
               WHERE NOT form.strict OR v.body @@ q.every_term
               ORDER BY CASE WHEN form.strict THEN ts_rank(v.body, q.every_term)
                             ELSE ts_rank_cd(v.body, q.any_term) END DESC,
                        v.id
               LIMIT $5 OFFSET $6"#,
            a.text,
            a.owner as _,
            &a.subjects.kinds,
            &a.subjects.values,
            a.page.limit.max(1),
            a.page.offset.max(0),
            a.text_config,
            a.form.any,
            a.form.none,
            SEARCH_CANDIDATES,
        )
        .fetch_all(tx)
        .await?)
    }
}

struct SearchArgs<'a> {
    text: &'a str,
    text_config: &'a str,
    form: &'a AnyWordForm,
    subjects: &'a SubjectPairs,
    owner: &'a UserId,
    page: SearchPage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchQuery<'a> {
    pub text: &'a str,
    pub text_config: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchPage {
    pub limit: i64,
    pub offset: i64,
}

struct SearchRow {
    id: DocumentId,
    folder_id: Option<DocumentFolderId>,
    name: String,
    format: String,
    mime_type: String,
    head_revision_id: Option<DocumentRevisionId>,
    template_id: Option<DocumentTemplateId>,
    owner_user_id: UserId,
    created_by: UserId,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    trashed_at: Option<DateTime<Utc>>,
    trashed_by: Option<UserId>,
    revision_id: DocumentRevisionId,
    snippet: String,
}

impl SearchRow {
    fn split(self) -> RepoResult<(Document, DocumentSearchHit)> {
        let hit = DocumentSearchHit {
            document_id: self.id.clone(),
            revision_id: self.revision_id,
            snippet: self.snippet,
        };
        let document = Document::try_from(DocumentRow {
            id: self.id,
            folder_id: self.folder_id,
            name: self.name,
            format: self.format,
            mime_type: self.mime_type,
            head_revision_id: self.head_revision_id,
            template_id: self.template_id,
            owner_user_id: self.owner_user_id,
            created_by: self.created_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
            trashed_at: self.trashed_at,
            trashed_by: self.trashed_by,
        })?;
        Ok((document, hit))
    }
}
