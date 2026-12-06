//! The boot check of `files.documents.search.textConfig`.
//!
//! The configured name must be a text-search configuration the database has, or
//! every index
//! write and every search would fail. The run loop calls it before serving,
//! and a missing configuration fails the boot.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_traits::RepositoryError;

use super::DocumentService;

/// Why the configured text-search configuration cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum SearchConfigError {
    #[error(
        "files.documents.search.textConfig is `{name}`, which is not a text-search configuration \
         of this database; install it or name an installed one (SELECT cfgname FROM pg_ts_config)"
    )]
    Missing { name: String },
    #[error("the text-search configuration could not be checked")]
    Check(#[from] RepositoryError),
}

impl DocumentService {
    pub async fn verify_search_config(&self) -> Result<(), SearchConfigError> {
        let name = &self.config.search.text_config;
        if self.repos.text_index.text_config_exists(name).await? {
            Ok(())
        } else {
            Err(SearchConfigError::Missing { name: name.clone() })
        }
    }
}
