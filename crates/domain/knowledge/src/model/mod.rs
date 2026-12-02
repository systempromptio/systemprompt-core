//! The knowledge model: the shared wire types and the content hash.
//!
//! Every type the routes and clients exchange lives in
//! `systemprompt_models::knowledge` and is re-exported here, so the server
//! and its clients name one set of types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sha2::{Digest, Sha256};
use systemprompt_identifiers::ContentHash;

pub use systemprompt_models::knowledge::*;

#[must_use]
pub fn content_hash(title: &str, description: &str, body: &str) -> ContentHash {
    let mut hasher = Sha256::new();
    hasher.update(title.as_bytes());
    hasher.update(b"\0");
    hasher.update(description.as_bytes());
    hasher.update(b"\0");
    hasher.update(body.as_bytes());
    ContentHash::new(hex::encode(hasher.finalize()))
}
