//! The keyset position of a recall or dispute listing, newest first, and its
//! opaque wire token. Like a fact listing's token it names the reader it
//! was minted for, so it only resumes that reader's listing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::UserId;

use super::CursorError;

/// Where a listing resumes, in its `at DESC, id DESC` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowCursor {
    pub at: DateTime<Utc>,
    pub id: String,
}

#[derive(Serialize, Deserialize)]
struct Token {
    reader: UserId,
    at: DateTime<Utc>,
    id: String,
}

impl RowCursor {
    #[must_use]
    pub fn new(at: DateTime<Utc>, id: impl Into<String>) -> Self {
        Self { at, id: id.into() }
    }

    #[must_use]
    pub fn encode(&self, reader: &UserId) -> String {
        let token = serde_json::json!({
            "reader": reader,
            "at": self.at,
            "id": self.id,
        });
        hex::encode(token.to_string())
    }

    pub fn decode(token: &str, reader: &UserId) -> Result<Self, CursorError> {
        let token: Token = serde_json::from_slice(&hex::decode(token)?)?;
        if &token.reader != reader {
            return Err(CursorError::Reader);
        }
        Ok(Self {
            at: token.at,
            id: token.id,
        })
    }
}
