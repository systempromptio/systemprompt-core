//! Applying a re-index plan to a variant's chunks.
//!
//! In one transaction, under the variant's row lock: every stored chunk the
//! plan does not keep is deleted, the kept ones are moved to their new sequence
//! (through negative numbers, so no two rows ever hold one place), the new ones
//! are added with the variant language's text-search configuration, and the
//! variant records the content hash its chunks were cut from.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::{PgConnection, PgPool};
use systemprompt_identifiers::{ContentHash, KnowledgeChunkId};

use crate::error::KnowledgeError;
use crate::ingest::reindex::{FreshChunk, ReindexPlan};
use crate::ingest::store::KnowledgeVariantKey;
use crate::language::fts_config;

pub(super) async fn apply_plan(
    pool: &PgPool,
    variant: &KnowledgeVariantKey,
    content_hash: &ContentHash,
    plan: &ReindexPlan,
) -> Result<(), KnowledgeError> {
    let kept_ids: Vec<String> = plan.kept.iter().map(|k| k.id.as_str().to_owned()).collect();
    let kept_seq: Vec<i32> = plan.kept.iter().map(|k| k.sequence).collect();
    let mut tx = pool.begin().await?;
    // Why: two runs may plan one variant at once; the second waits here and
    // its plan then replaces the first's whole, so no two rows share a place.
    sqlx::query!(
        "SELECT 1 AS locked FROM knowledge_variants WHERE document_id = $1 AND lang = $2 FOR UPDATE",
        variant.document as _,
        variant.lang
    )
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM knowledge_chunks
          WHERE document_id = $1 AND lang = $2 AND NOT (id = ANY($3::text[]))",
        variant.document as _,
        variant.lang,
        kept_ids.as_slice()
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE knowledge_chunks SET sequence = -1 - sequence WHERE document_id = $1 AND lang = $2",
        variant.document as _,
        variant.lang
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE knowledge_chunks c SET sequence = kept.sequence
           FROM UNNEST($1::text[], $2::int4[]) AS kept(id, sequence)
          WHERE c.id = kept.id",
        kept_ids.as_slice(),
        kept_seq.as_slice()
    )
    .execute(&mut *tx)
    .await?;
    insert_fresh(&mut tx, variant, &plan.inserted).await?;
    sqlx::query!(
        "UPDATE knowledge_variants SET indexed_hash = $3 WHERE document_id = $1 AND lang = $2",
        variant.document as _,
        variant.lang,
        content_hash as _
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn insert_fresh(
    conn: &mut PgConnection,
    variant: &KnowledgeVariantKey,
    fresh: &[FreshChunk],
) -> Result<(), KnowledgeError> {
    if fresh.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = fresh
        .iter()
        .map(|_| KnowledgeChunkId::generate().as_str().to_owned())
        .collect();
    let sequences: Vec<i32> = fresh.iter().map(|c| c.sequence).collect();
    let headings: Vec<String> = fresh.iter().map(|c| c.heading_path.clone()).collect();
    let contents: Vec<String> = fresh.iter().map(|c| c.content.clone()).collect();
    let hashes: Vec<String> = fresh
        .iter()
        .map(|c| c.content_hash.as_str().to_owned())
        .collect();
    sqlx::query!(
        "INSERT INTO knowledge_chunks
                (id, document_id, lang, sequence, heading_path, content, content_hash, fts_config)
         SELECT fresh.id, $1, $2, fresh.sequence, fresh.heading, fresh.content, fresh.hash,
                $3::text::regconfig
           FROM UNNEST($4::text[], $5::int4[], $6::text[], $7::text[], $8::text[])
                AS fresh(id, sequence, heading, content, hash)",
        variant.document as _,
        variant.lang,
        fts_config(&variant.lang),
        ids.as_slice(),
        sequences.as_slice(),
        headings.as_slice(),
        contents.as_slice(),
        hashes.as_slice()
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
