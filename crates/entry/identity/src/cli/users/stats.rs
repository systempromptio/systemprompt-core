//! `admin users stats` command.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use anyhow::Result;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_extension::cli::CommandHost;
use systemprompt_security::authz::AdminAuthority;
use systemprompt_users::{UserAdminReadsService, UserRepository};

use super::types::UserStatsOutput;
use systemprompt_extension::cli::{CliConfig, CommandOutput};

pub(super) async fn execute(host: &dyn CommandHost) -> Result<CommandOutput> {
    execute_with_pool(
        &systemprompt_database::pool_from_handle(host.db().await?)?,
        host.output(),
    )
    .await
}

pub(super) async fn execute_with_pool(pool: &DbPool, _config: &CliConfig) -> Result<CommandOutput> {
    let operator = AdminAuthority::__from_operator();
    let reads = UserAdminReadsService::new(Arc::new(UserRepository::new(pool)));

    let stats = reads.get_stats(&operator).await?;

    let output = UserStatsOutput {
        total: stats.total,
        created_24h: stats.created_24h,
        created_7d: stats.created_7d,
        created_30d: stats.created_30d,
        active: stats.active,
        suspended: stats.suspended,
        admins: stats.admins,
        anonymous: stats.anonymous,
        bots: stats.bots,
        oldest_user: stats.oldest_user,
        newest_user: stats.newest_user,
    };

    Ok(CommandOutput::card_value("User Statistics", &output))
}
