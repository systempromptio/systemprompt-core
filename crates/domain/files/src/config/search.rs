//! The `files.documents.search` section: the Postgres text-search
//! configuration (`textConfig`, default `simple`) the search index is built
//! with and every search query is parsed with.
//!
//! Each index row records the configuration its vector was built with, and a
//! search reads only the rows built with the configured one. After a change,
//! `document_text_reconfigure` rebuilds the other rows from their stored
//! plain text in bounded batches; until it has, they are absent from search.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

pub const DEFAULT_TEXT_SEARCH_CONFIG: &str = "simple";
const MAX_TEXT_SEARCH_CONFIG_LEN: usize = 127;

/// The text-search configuration of the document search index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentSearchConfig {
    #[serde(default = "default_text_config")]
    pub text_config: String,
}

fn default_text_config() -> String {
    DEFAULT_TEXT_SEARCH_CONFIG.to_owned()
}

impl Default for DocumentSearchConfig {
    fn default() -> Self {
        Self {
            text_config: default_text_config(),
        }
    }
}

impl DocumentSearchConfig {
    #[must_use]
    pub fn has_valid_name(&self) -> bool {
        let name = self.text_config.as_str();
        name.len() <= MAX_TEXT_SEARCH_CONFIG_LEN
            && !name.is_empty()
            && name.split('.').count() <= 2
            && name.split('.').all(|part| {
                part.chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
    }
}
