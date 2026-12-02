//! Content hashes: what decides whether a document or a chunk changed.
//!
//! A hash is the lowercase hex SHA-256 of the text as it is indexed. The
//! document hash covers the title, the description and the body, so an edit to
//! any of them queues the document again; a chunk hash covers its heading trail
//! and its text, so a chunk that moved under another heading is embedded again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sha2::{Digest, Sha256};
use systemprompt_identifiers::ContentHash;

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn document_hash(title: &str, description: &str, body: &str) -> ContentHash {
    crate::model::content_hash(title, description, body)
}

pub fn chunk_hash(heading_path: &str, content: &str) -> ContentHash {
    ContentHash::new(sha256_hex(
        format!("{heading_path}\u{1f}{content}").as_bytes(),
    ))
}

pub fn embedding_input(title: &str, heading_path: &str, content: &str) -> String {
    let mut prefix = title.trim().to_owned();
    if !heading_path.is_empty() {
        if !prefix.is_empty() {
            prefix.push_str(" > ");
        }
        prefix.push_str(heading_path);
    }
    if prefix.is_empty() {
        content.to_owned()
    } else {
        format!("{prefix}\n\n{content}")
    }
}
