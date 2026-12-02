//! The knowledge tables: each table's declarative DDL and the columns the
//! schema validator requires of it, and the routine that turns vectors on.
//!
//! A fresh database installs these files as the baseline; a later change to
//! an established table is a numbered migration, never an edit here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub type SchemaEntry = (&'static str, &'static str, &'static [&'static str]);

pub const KNOWLEDGE_SCHEMAS: &[SchemaEntry] = &[
    (
        "knowledge_spaces",
        include_str!("knowledge_spaces.sql"),
        &["id", "slug", "langs", "property_schema", "created_by"],
    ),
    (
        "knowledge_documents",
        include_str!("knowledge_documents.sql"),
        &[
            "id",
            "space_id",
            "parent_id",
            "position",
            "inherit_access",
            "trashed_at",
        ],
    ),
    (
        "knowledge_variants",
        include_str!("knowledge_variants.sql"),
        &["document_id", "lang", "content_hash", "revision"],
    ),
    (
        "knowledge_revisions",
        include_str!("knowledge_revisions.sql"),
        &["document_id", "lang", "revision"],
    ),
    (
        "knowledge_grants",
        include_str!("knowledge_grants.sql"),
        &[
            "space_id",
            "document_id",
            "subject_kind",
            "subject_id",
            "level",
        ],
    ),
    (
        "knowledge_access",
        include_str!("knowledge_access.sql"),
        &["document_id", "subject_kind", "subject_id", "level"],
    ),
    (
        "knowledge_chunks",
        include_str!("knowledge_chunks.sql"),
        &["document_id", "lang", "sequence", "search_vector"],
    ),
    (
        "knowledge_embedding_usage",
        include_str!("knowledge_embedding_usage.sql"),
        &["fingerprint", "input_tokens"],
    ),
    (
        "knowledge_rag_rules",
        include_str!("knowledge_rag_rules.sql"),
        &["scope", "mode"],
    ),
    (
        "knowledge_index_jobs",
        include_str!("knowledge_index_jobs.sql"),
        &["document_id", "lang", "content_hash", "state"],
    ),
    (
        "knowledge_query_cache",
        include_str!("knowledge_query_cache.sql"),
        &["query_hash", "embedding"],
    ),
    (
        "knowledge_uploads",
        include_str!("knowledge_uploads.sql"),
        &["id", "user_id", "expires_at"],
    ),
    (
        "knowledge_assets",
        include_str!("knowledge_assets.sql"),
        &["id", "document_id", "storage_ref"],
    ),
    (
        "knowledge_search_log",
        include_str!("knowledge_search_log.sql"),
        &["kind", "document_ids"],
    ),
    (
        "knowledge_admin_audit",
        include_str!("knowledge_admin_audit.sql"),
        &["actor_id", "action"],
    ),
];

pub const KNOWLEDGE_ROUTINES: &[&str] = &[include_str!("knowledge_vectors.sql")];
