//! The files member's estate-wide reads.
//!
//! Every read here crosses owners: the list and path search over every
//! user's files, the AI-image list and count over every user, and the
//! storage statistics. Each method takes an [`AdminAuthority`], which only
//! an admin route's handler, an operator CLI command or a scheduled job can
//! build, and the repository functions behind them are crate-private.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::auth::AdminAuthority;

use crate::error::FilesResult;
use crate::models::File;
use crate::repository::{FileRepository, FileStats};

/// Estate-wide reads of the files member, each on proven admin authority.
#[derive(Debug, Clone)]
pub struct FileAdminReadsService {
    repository: FileRepository,
}

impl FileAdminReadsService {
    #[must_use]
    pub const fn new(repository: FileRepository) -> Self {
        Self { repository }
    }

    pub async fn list_all(
        &self,
        _: &AdminAuthority,
        limit: i64,
        offset: i64,
    ) -> FilesResult<Vec<File>> {
        self.repository.list_all(limit, offset).await
    }

    pub async fn search_by_path(
        &self,
        _: &AdminAuthority,
        query: &str,
        limit: i64,
    ) -> FilesResult<Vec<File>> {
        self.repository.search_by_path(query, limit).await
    }

    pub async fn list_ai_images(
        &self,
        _: &AdminAuthority,
        limit: i64,
        offset: i64,
    ) -> FilesResult<Vec<File>> {
        self.repository.list_ai_images(limit, offset).await
    }

    pub async fn count_ai_images(&self, _: &AdminAuthority) -> FilesResult<i64> {
        self.repository.count_ai_images().await
    }

    pub async fn get_stats(&self, _: &AdminAuthority) -> FilesResult<FileStats> {
        self.repository.get_stats().await
    }
}
