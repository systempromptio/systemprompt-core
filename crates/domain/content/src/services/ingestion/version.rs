//! The version hash ingestion compares to decide whether a stored content row
//! is stale. Every field the ingestion writes to the row takes part, each
//! length-prefixed so adjacent fields cannot run into one another.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use systemprompt_identifiers::CategoryId;

use crate::models::ContentLinkMetadata;

#[derive(Debug, Clone, Copy)]
pub(crate) struct VersionFields<'a> {
    pub(crate) title: &'a str,
    pub(crate) description: &'a str,
    pub(crate) body: &'a str,
    pub(crate) author: &'a str,
    pub(crate) published_at: &'a DateTime<Utc>,
    pub(crate) public: bool,
    pub(crate) keywords: &'a str,
    pub(crate) kind: &'a str,
    pub(crate) image: Option<&'a str>,
    pub(crate) category_id: Option<&'a CategoryId>,
    pub(crate) links: &'a [ContentLinkMetadata],
}

fn update_field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn update_optional(hasher: &mut Sha256, value: Option<&str>) {
    match value {
        Some(text) => {
            hasher.update([1_u8]);
            update_field(hasher, text.as_bytes());
        },
        None => hasher.update([0_u8]),
    }
}

pub(crate) fn compute_version_hash(fields: &VersionFields<'_>) -> String {
    let mut hasher = Sha256::new();
    update_field(&mut hasher, fields.title.as_bytes());
    update_field(&mut hasher, fields.body.as_bytes());
    update_field(&mut hasher, fields.description.as_bytes());
    update_field(&mut hasher, fields.author.as_bytes());
    update_field(&mut hasher, fields.published_at.to_rfc3339().as_bytes());
    hasher.update([u8::from(fields.public)]);
    update_field(&mut hasher, fields.keywords.as_bytes());
    update_field(&mut hasher, fields.kind.as_bytes());
    update_optional(&mut hasher, fields.image);
    update_optional(&mut hasher, fields.category_id.map(CategoryId::as_str));
    hasher.update((fields.links.len() as u64).to_le_bytes());
    for link in fields.links {
        update_field(&mut hasher, link.title.as_bytes());
        update_field(&mut hasher, link.url.as_bytes());
    }
    hex::encode(hasher.finalize())
}
