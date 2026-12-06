//! `core files search` command.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use anyhow::{Result, anyhow};
use clap::Args;
use systemprompt_database::DbPool;
use systemprompt_files::{FileAdminReadsService, FileRepository};
use systemprompt_security::authz::AdminAuthority;

use super::types::FileSearchOutput;
use systemprompt_database::pool_from_handle;
use systemprompt_extension::cli::{CommandHost, CommandOutput, FileSummary};

#[derive(Debug, Clone, Args)]
pub struct SearchArgs {
    #[arg(help = "Search query (matches file paths)")]
    pub query: String,

    #[arg(long, default_value = "20", help = "Maximum number of results")]
    pub limit: i64,
}

pub(super) async fn execute(args: SearchArgs, host: &dyn CommandHost) -> Result<CommandOutput> {
    execute_with_pool(args, &pool_from_handle(host.db().await?)?).await
}

pub(super) async fn execute_with_pool(args: SearchArgs, pool: &DbPool) -> Result<CommandOutput> {
    if args.query.trim().is_empty() {
        return Err(anyhow!("Search query cannot be empty"));
    }

    let reads = FileAdminReadsService::new(FileRepository::new(pool));

    let found_files = reads
        .search_by_path(&AdminAuthority::__from_operator(), &args.query, args.limit)
        .await?;

    let total = found_files.len() as i64;
    let files: Vec<FileSummary> = found_files
        .into_iter()
        .map(|f| FileSummary {
            id: f.id,
            path: f.path,
            public_url: f.public_url,
            mime_type: f.mime_type,
            size_bytes: f.size_bytes,
            ai_content: f.ai_content,
            created_at: f.created_at,
        })
        .collect();

    let output = FileSearchOutput {
        files,
        query: args.query,
        total,
    };

    Ok(CommandOutput::table_of(
        vec!["id", "path", "mime_type", "size_bytes", "created_at"],
        &output.files,
    )
    .with_title("File Search Results"))
}
