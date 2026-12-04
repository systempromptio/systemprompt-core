//! The users table `database_cleanup` prunes: `user_sessions` rows idle
//! and expired past `retention.user_sessions_days`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_database::DbPool;
use systemprompt_extension::{Contributions, RetentionDecl, RetentionTarget};
use systemprompt_traits::{JobContext, ProviderError, ProviderResult, RetentionPurge};

use crate::SessionRepository;

#[derive(Debug, Clone, Copy)]
pub struct UserSessionsPurge;

#[async_trait]
impl RetentionPurge for UserSessionsPurge {
    fn table(&self) -> &'static str {
        RetentionTarget::UserSessions.table()
    }

    async fn purge_before(
        &self,
        ctx: &JobContext,
        cutoff: DateTime<Utc>,
        batch: i64,
    ) -> ProviderResult<u64> {
        let db = Arc::clone(ctx.get::<DbPool>()?);
        SessionRepository::new(&db)
            .purge_before(cutoff, batch)
            .await
            .map_err(|e| ProviderError::Internal(Box::new(e)))
    }
}

pub(crate) fn contribute(c: &mut Contributions<'_>) {
    c.retention(RetentionDecl::Purge(Arc::new(UserSessionsPurge)));
}
