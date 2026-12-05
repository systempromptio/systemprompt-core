//! `admin users count` command.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use anyhow::Result;
use clap::Args;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_extension::cli::CommandHost;
use systemprompt_security::authz::AdminAuthority;
use systemprompt_users::{UserAdminReadsService, UserRepository};

use super::types::{UserCountBreakdownOutput, UserCountOutput};
use systemprompt_extension::cli::{CliConfig, CommandOutput};

#[derive(Debug, Clone, Copy, Args)]
pub struct CountArgs {
    #[arg(long, help = "Show breakdown by status and role")]
    pub breakdown: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum CountResult {
    Simple(UserCountOutput),
    Breakdown(UserCountBreakdownOutput),
}

pub(super) async fn execute(args: CountArgs, host: &dyn CommandHost) -> Result<CommandOutput> {
    execute_with_pool(
        args,
        &systemprompt_database::pool_from_handle(host.db().await?)?,
        host.output(),
    )
    .await
}

pub(super) async fn execute_with_pool(
    args: CountArgs,
    pool: &DbPool,
    _config: &CliConfig,
) -> Result<CommandOutput> {
    let operator = AdminAuthority::__from_operator();
    let reads = UserAdminReadsService::new(Arc::new(UserRepository::new(pool)));

    if args.breakdown {
        let breakdown = reads.count_with_breakdown(&operator).await?;

        let output = UserCountBreakdownOutput {
            total: breakdown.total,
            by_status: breakdown.by_status,
            by_role: breakdown.by_role,
        };

        Ok(CommandOutput::card_value(
            "User Count Breakdown",
            &CountResult::Breakdown(output),
        ))
    } else {
        let count = reads.count(&operator).await?;
        let output = UserCountOutput { count };

        Ok(CommandOutput::card_value(
            "User Count",
            &CountResult::Simple(output),
        ))
    }
}
