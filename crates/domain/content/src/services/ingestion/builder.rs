//! Constructs [`Content`] records from parsed frontmatter and computes the
//! version hash used to detect content changes between ingestion passes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::version::{self, VersionFields};
use crate::error::ContentError;
use crate::models::{Content, ContentMetadata};
use systemprompt_identifiers::{CategoryId, ContentId, LocaleCode, SourceId};

pub(super) fn create_content_from_metadata(
    metadata: &ContentMetadata,
    content_text: &str,
    source_id: SourceId,
    category_id: CategoryId,
) -> Result<Content, ContentError> {
    let id = ContentId::generate();
    let slug = metadata.slug.clone();

    let published_at = chrono::NaiveDate::parse_from_str(&metadata.published_at, "%Y-%m-%d")
        .map_err(|source| ContentError::InvalidDate {
            value: metadata.published_at.clone(),
            source,
        })?
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| ContentError::Parse(crate::error::ContentParseError::InvalidDatetime))?
        .and_local_timezone(chrono::Utc)
        .single()
        .ok_or_else(|| ContentError::Parse(crate::error::ContentParseError::AmbiguousTimezone))?;

    Ok(Content {
        id,
        slug,
        locale: metadata.locale.clone().unwrap_or_else(LocaleCode::english),
        title: metadata.title.clone(),
        description: metadata.description.clone(),
        body: content_text.to_owned(),
        author: metadata.author.clone(),
        published_at,
        keywords: metadata.keywords.clone(),
        kind: metadata.kind.clone(),
        image: metadata.image.clone(),
        category_id: Some(category_id),
        source_id,
        version_hash: String::new(),
        public: metadata.public.unwrap_or(true),
        links: sqlx::types::Json(metadata.links.clone()),
        updated_at: chrono::Utc::now(),
    })
}

pub(super) fn compute_version_hash(content: &Content) -> String {
    version::compute_version_hash(&VersionFields {
        title: &content.title,
        description: &content.description,
        body: &content.body,
        author: &content.author,
        published_at: &content.published_at,
        public: content.public,
        keywords: &content.keywords,
        kind: &content.kind,
        image: content.image.as_deref(),
        category_id: content.category_id.as_ref(),
        links: &content.links.0,
    })
}
