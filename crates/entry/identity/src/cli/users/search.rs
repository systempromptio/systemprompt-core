//! `admin users search` command.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use anyhow::Result;
use clap::Args;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_extension::cli::CommandHost;
use systemprompt_security::authz::AdminAuthority;
use systemprompt_users::{UserAdminReadsService, UserRepository};

use super::types::{UserListOutput, UserSummary};
use systemprompt_extension::cli::{CliConfig, CommandOutput};

#[derive(Debug, Args)]
pub struct SearchArgs {
    pub query: String,

    #[arg(long, default_value = "20")]
    pub limit: i64,

    #[arg(long)]
    pub include_anonymous: bool,
}

pub(super) async fn execute(args: SearchArgs, host: &dyn CommandHost) -> Result<CommandOutput> {
    execute_with_pool(
        args,
        &systemprompt_database::pool_from_handle(host.db().await?)?,
        host.output(),
    )
    .await
}

pub(super) async fn execute_with_pool(
    args: SearchArgs,
    pool: &DbPool,
    _config: &CliConfig,
) -> Result<CommandOutput> {
    let operator = AdminAuthority::__from_operator();
    let reads = UserAdminReadsService::new(Arc::new(UserRepository::new(pool)));

    let users = if args.include_anonymous {
        reads
            .search_including_anonymous(&operator, &args.query, args.limit)
            .await?
    } else {
        reads.search(&operator, &args.query, args.limit).await?
    };
    let total = users.len() as i64;

    let output = UserListOutput {
        users: users
            .iter()
            .map(|u| UserSummary {
                id: u.id.clone(),
                name: u.name.clone(),
                email: u.email.clone(),
                status: u.status.to_string(),
                roles: u.roles.clone(),
                created_at: u.created_at,
            })
            .collect(),
        total,
        limit: args.limit,
        offset: 0,
    };

    Ok(CommandOutput::table_of(
        vec!["id", "name", "email", "status", "roles"],
        &output.users,
    )
    .with_title("User Search Results"))
}
