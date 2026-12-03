//! The two ranked arms of a search, and the writing of vectors.
//!
//! Both arms read the chunks of documents inside the reader's scope that are
//! not trashed, narrowed by the filters ([`SCOPE`]), and return chunk ids
//! best first: the text arm by `ts_rank` of `websearch_to_tsquery` in each
//! chunk's own configuration, the vector arm by cosine distance to the query
//! among the chunks embedded with the query's fingerprint. A property filter
//! keeps a variant whose value of every named property equals the one asked,
//! and whose properties asked to be unset are blank. These statements are
//! built at run time because the `embedding` column exists only where
//! pgvector was found; the vector statements run only once it is known to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::postgres::PgArguments;
use sqlx::query::QueryScalar;
use sqlx::types::Json;
use sqlx::{AssertSqlSafe, PgPool, Postgres};
use systemprompt_identifiers::KnowledgeChunkId;

use crate::ingest::bisect::Vectored;
use crate::ingest::embed::vector_literal;
use crate::search::scope::ReaderScope;
use crate::search::store::{KnowledgeSearchFilters, VectorQuery};

const SCOPE: &str = "
      FROM knowledge_chunks c
      JOIN knowledge_documents d ON d.id = c.document_id
      JOIN knowledge_variants v ON v.document_id = c.document_id AND v.lang = c.lang
     WHERE d.trashed_at IS NULL
       AND (d.space_id = ANY($1::text[]) OR d.id = ANY($2::text[]))
       AND (cardinality($3::text[]) = 0 OR d.space_id = ANY($3::text[]))
       AND ($4::text IS NULL OR c.lang = $4)
       AND ($5::text IS NULL OR d.id IN (
             WITH RECURSIVE below AS (
                 SELECT id FROM knowledge_documents WHERE id = $5
                 UNION ALL
                 SELECT k.id FROM knowledge_documents k JOIN below b ON k.parent_id = b.id)
             SELECT id FROM below))
       AND NOT EXISTS (SELECT 1 FROM jsonb_each($6::jsonb) AS w(key, value)
                        WHERE v.properties -> w.key IS DISTINCT FROM w.value)
       AND NOT EXISTS (SELECT 1 FROM UNNEST($7::text[]) AS u(key)
                        WHERE COALESCE(v.properties -> u.key, 'null'::jsonb)
                              NOT IN ('null'::jsonb, 'false'::jsonb, '\"\"'::jsonb, '[]'::jsonb))";

type ScopeQuery<'q> = QueryScalar<'q, Postgres, String, PgArguments>;

struct ScopeParams {
    spaces: Vec<String>,
    documents: Vec<String>,
    narrowed: Vec<String>,
    lang: Option<String>,
    under: Option<String>,
    carried: Json<crate::model::PropertyValues>,
    unset: Vec<String>,
}

impl ScopeParams {
    fn new(scope: &ReaderScope, filters: &KnowledgeSearchFilters) -> Self {
        Self {
            spaces: scope
                .spaces
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            documents: scope
                .documents
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            narrowed: filters
                .spaces
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            lang: filters.lang.clone(),
            under: filters.under.as_ref().map(|id| id.as_str().to_owned()),
            carried: Json(filters.properties.carried.clone()),
            unset: filters.properties.unset.clone(),
        }
    }

    fn bind(self, query: ScopeQuery<'_>) -> ScopeQuery<'_> {
        query
            .bind(self.spaces)
            .bind(self.documents)
            .bind(self.narrowed)
            .bind(self.lang)
            .bind(self.under)
            .bind(self.carried)
            .bind(self.unset)
    }
}

pub(super) async fn text_arm(
    pool: &PgPool,
    scope: &ReaderScope,
    filters: &KnowledgeSearchFilters,
    query: &str,
    limit: i64,
) -> Result<Vec<KnowledgeChunkId>, sqlx::Error> {
    // Why: the text is this module's constants alone; every value is bound.
    let sql = format!(
        "SELECT c.id {SCOPE}
           AND c.search_vector @@ websearch_to_tsquery(c.fts_config, $8)
         ORDER BY ts_rank(c.search_vector, websearch_to_tsquery(c.fts_config, $8)) DESC, c.id
         LIMIT $9"
    );
    let ids = ScopeParams::new(scope, filters)
        .bind(sqlx::query_scalar::<_, String>(AssertSqlSafe(sql)))
        .bind(query)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(ids.into_iter().map(KnowledgeChunkId::new).collect())
}

pub(super) async fn vector_arm(
    pool: &PgPool,
    scope: &ReaderScope,
    filters: &KnowledgeSearchFilters,
    query: &VectorQuery<'_>,
    limit: i64,
) -> Result<Vec<KnowledgeChunkId>, sqlx::Error> {
    // Why: the text is this module's constants alone; every value is bound.
    let sql = format!(
        "SELECT c.id {SCOPE}
           AND c.embedding IS NOT NULL AND c.embedding_fingerprint = $8
         ORDER BY c.embedding <=> $9::text::vector, c.id
         LIMIT $10"
    );
    let ids = ScopeParams::new(scope, filters)
        .bind(sqlx::query_scalar::<_, String>(AssertSqlSafe(sql)))
        .bind(query.fingerprint)
        .bind(query.vector)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(ids.into_iter().map(KnowledgeChunkId::new).collect())
}

pub(super) async fn store_vectors(
    pool: &PgPool,
    fingerprint: &str,
    vectors: &[Vectored],
) -> Result<(), sqlx::Error> {
    let ids: Vec<String> = vectors.iter().map(|v| v.id.as_str().to_owned()).collect();
    let literals: Vec<String> = vectors.iter().map(|v| vector_literal(&v.vector)).collect();
    let hashes: Vec<String> = vectors
        .iter()
        .map(|v| v.context_hash.as_str().to_owned())
        .collect();
    sqlx::query(
        "UPDATE knowledge_chunks c
            SET embedding = fresh.vector::vector, embedding_fingerprint = $1,
                embedded_at = CURRENT_TIMESTAMP, context_hash = fresh.hash, has_error = false
           FROM UNNEST($2::text[], $3::text[], $4::text[]) AS fresh(id, vector, hash)
          WHERE c.id = fresh.id",
    )
    .bind(fingerprint)
    .bind(ids)
    .bind(literals)
    .bind(hashes)
    .execute(pool)
    .await?;
    Ok(())
}
