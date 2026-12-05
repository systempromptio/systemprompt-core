//! The users member's estate-wide reads.
//!
//! Every read here crosses users: account lists, searches and counts over
//! the whole population, its statistics, and the device list. Each method
//! takes an [`AdminAuthority`], which only an admin handler (from the
//! authenticator's admin principal), an operator CLI command or a scheduled
//! job can build, and the repository functions behind them are
//! crate-private, so a caller that never proved admin authority cannot reach
//! them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::Arc;

use systemprompt_identifiers::UserId;
use systemprompt_models::devices::AdminDeviceRow;
use systemprompt_security::authz::AdminAuthority;

use super::device_push_service::ADMIN_DEVICE_LIST_LIMIT;
use crate::error::Result;
use crate::models::{User, UserCountBreakdown, UserStats, UserWithSessions};
use crate::repository::UserRepository;

/// Estate-wide reads of the users member, each on proven admin authority.
#[derive(Debug, Clone)]
pub struct UserAdminReadsService {
    repository: Arc<UserRepository>,
}

impl UserAdminReadsService {
    #[must_use]
    pub const fn new(repository: Arc<UserRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(&self, _: &AdminAuthority, limit: i64, offset: i64) -> Result<Vec<User>> {
        self.repository.list(limit, offset, false).await
    }

    pub async fn list_including_anonymous(
        &self,
        _: &AdminAuthority,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<User>> {
        self.repository.list(limit, offset, true).await
    }

    pub async fn list_all(&self, _: &AdminAuthority) -> Result<Vec<User>> {
        self.repository.list_all().await
    }

    pub async fn search(&self, _: &AdminAuthority, query: &str, limit: i64) -> Result<Vec<User>> {
        self.repository.search(query, limit, false).await
    }

    pub async fn search_including_anonymous(
        &self,
        _: &AdminAuthority,
        query: &str,
        limit: i64,
    ) -> Result<Vec<User>> {
        self.repository.search(query, limit, true).await
    }

    pub async fn count(&self, _: &AdminAuthority) -> Result<i64> {
        self.repository.count().await
    }

    pub async fn count_including_anonymous(&self, _: &AdminAuthority) -> Result<i64> {
        self.repository.count_including_anonymous().await
    }

    pub async fn count_with_breakdown(&self, _: &AdminAuthority) -> Result<UserCountBreakdown> {
        let total = self.repository.count().await?;
        let by_status: HashMap<String, i64> = self
            .repository
            .count_by_status()
            .await?
            .into_iter()
            .collect();
        let by_role: HashMap<String, i64> =
            self.repository.count_by_role().await?.into_iter().collect();
        Ok(UserCountBreakdown {
            total,
            by_status,
            by_role,
        })
    }

    pub async fn get_stats(&self, _: &AdminAuthority) -> Result<UserStats> {
        self.repository.get_stats().await
    }

    pub async fn list_non_anonymous_with_sessions(
        &self,
        _: &AdminAuthority,
        limit: i64,
    ) -> Result<Vec<UserWithSessions>> {
        self.repository
            .list_non_anonymous_with_sessions(limit)
            .await
    }

    pub async fn list_devices(
        &self,
        _: &AdminAuthority,
        user: Option<&UserId>,
    ) -> Result<Vec<AdminDeviceRow>> {
        self.repository
            .list_admin_devices(user, ADMIN_DEVICE_LIST_LIMIT)
            .await
    }
}
