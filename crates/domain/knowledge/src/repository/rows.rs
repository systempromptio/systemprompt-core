//! The rows the queries read and how each becomes a model value.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::types::Json;
use systemprompt_identifiers::{ContentHash, KnowledgeDocumentId, KnowledgeSpaceId, UserId};

use crate::error::KnowledgeError;
use crate::model::{
    KnowledgeAccessEntry, KnowledgeDocument, KnowledgeFrontMatter, KnowledgeGrant, KnowledgeLevel,
    KnowledgeRevision, KnowledgeSpace, KnowledgeSubject, KnowledgeSubjectKind, KnowledgeTreeNode,
    KnowledgeVariant, PropertySchema, PropertyValues,
};

pub(super) struct SpaceRow {
    pub id: KnowledgeSpaceId,
    pub slug: String,
    pub name: String,
    pub default_lang: String,
    pub langs: Vec<String>,
    pub property_schema: Json<PropertySchema>,
    pub created_by: Option<UserId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<SpaceRow> for KnowledgeSpace {
    fn from(row: SpaceRow) -> Self {
        Self {
            properties: row.property_schema.0,
            id: row.id,
            slug: row.slug,
            name: row.name,
            default_lang: row.default_lang,
            langs: row.langs,
            created_by: row.created_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

pub(super) struct DocumentRow {
    pub id: KnowledgeDocumentId,
    pub space_id: KnowledgeSpaceId,
    pub parent_id: Option<KnowledgeDocumentId>,
    pub position: i32,
    pub slug: String,
    pub icon: Option<String>,
    pub rag_mode: String,
    pub inherit_access: bool,
    pub created_by: Option<UserId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub trashed_at: Option<DateTime<Utc>>,
}

impl TryFrom<DocumentRow> for KnowledgeDocument {
    type Error = KnowledgeError;

    fn try_from(row: DocumentRow) -> Result<Self, Self::Error> {
        Ok(Self {
            rag_mode: row.rag_mode.parse()?,
            id: row.id,
            space: row.space_id,
            parent: row.parent_id,
            position: row.position,
            slug: row.slug,
            icon: row.icon,
            inherit_access: row.inherit_access,
            created_by: row.created_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
            trashed_at: row.trashed_at,
        })
    }
}

pub(super) struct NodeRow {
    pub id: KnowledgeDocumentId,
    pub parent_id: Option<KnowledgeDocumentId>,
    pub inherit_access: bool,
}

impl From<NodeRow> for KnowledgeTreeNode {
    fn from(row: NodeRow) -> Self {
        Self {
            id: row.id,
            parent: row.parent_id,
            inherit_access: row.inherit_access,
        }
    }
}

pub(super) struct VariantRow {
    pub document_id: KnowledgeDocumentId,
    pub lang: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub front_matter: Json<KnowledgeFrontMatter>,
    pub properties: Json<PropertyValues>,
    pub content_hash: ContentHash,
    pub revision: i32,
    pub updated_by: Option<UserId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<VariantRow> for KnowledgeVariant {
    fn from(row: VariantRow) -> Self {
        Self {
            front_matter: row.front_matter.0,
            properties: row.properties.0,
            document: row.document_id,
            lang: row.lang,
            title: row.title,
            description: row.description,
            body: row.body,
            content_hash: row.content_hash,
            revision: row.revision,
            updated_by: row.updated_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

pub(super) struct RevisionRow {
    pub document_id: KnowledgeDocumentId,
    pub lang: String,
    pub revision: i32,
    pub title: String,
    pub description: String,
    pub body: String,
    pub front_matter: Json<KnowledgeFrontMatter>,
    pub properties: Json<PropertyValues>,
    pub content_hash: ContentHash,
    pub author_id: Option<UserId>,
    pub created_at: DateTime<Utc>,
}

impl From<RevisionRow> for KnowledgeRevision {
    fn from(row: RevisionRow) -> Self {
        Self {
            front_matter: row.front_matter.0,
            properties: row.properties.0,
            document: row.document_id,
            lang: row.lang,
            number: row.revision,
            title: row.title,
            description: row.description,
            body: row.body,
            content_hash: row.content_hash,
            author: row.author_id,
            created_at: row.created_at,
        }
    }
}

pub(super) struct GrantRow {
    pub space_id: KnowledgeSpaceId,
    pub document_id: Option<KnowledgeDocumentId>,
    pub subject_kind: String,
    pub subject_id: String,
    pub level: i16,
}

impl TryFrom<GrantRow> for KnowledgeGrant {
    type Error = KnowledgeError;

    fn try_from(row: GrantRow) -> Result<Self, Self::Error> {
        Ok(Self {
            space: row.space_id,
            document: row.document_id,
            subject: subject(&row.subject_kind, row.subject_id)?,
            level: level(row.level)?,
        })
    }
}

pub(super) struct AccessRow {
    pub document_id: KnowledgeDocumentId,
    pub subject_kind: String,
    pub subject_id: String,
    pub level: i16,
}

impl TryFrom<AccessRow> for KnowledgeAccessEntry {
    type Error = KnowledgeError;

    fn try_from(row: AccessRow) -> Result<Self, Self::Error> {
        Ok(Self {
            document: row.document_id,
            subject: subject(&row.subject_kind, row.subject_id)?,
            level: level(row.level)?,
        })
    }
}

pub(super) fn level(stored: i16) -> Result<KnowledgeLevel, KnowledgeError> {
    KnowledgeLevel::from_db(stored).ok_or(KnowledgeError::Corrupt("access level"))
}

fn subject(kind: &str, id: String) -> Result<KnowledgeSubject, KnowledgeError> {
    let kind = KnowledgeSubjectKind::parse(kind).ok_or(KnowledgeError::Corrupt("subject kind"))?;
    Ok(KnowledgeSubject { kind, id })
}
