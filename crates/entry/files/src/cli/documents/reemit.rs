//! `admin documents reemit` command: the operator's capture backfill.
//!
//! It re-emits `document.revision.landed` for the head revisions of live
//! documents under `--folder` (the folder and every live descendant) and/or
//! owned by `--owner` (a user id, or a verified email address), at most
//! `--limit` events (default 100, at most 10 000), skipping every head the
//! brain's capture ledger reports read, so a run after the pipeline has
//! drained emits nothing. `--dry-run` reports what it would emit and writes
//! nothing. Each event carries the landing's own payload with `reemitted_by`
//! naming the operator. The command refuses when the composition has no
//! brain, the profile disables it, or the document store is disabled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use anyhow::{Result, anyhow, bail};
use clap::Args;
use serde::Serialize;
use systemprompt_extension::brain::DynCaptureLedger;
use systemprompt_extension::cli::CommandOutput;
use systemprompt_files::documents::DocumentsHandles;
use systemprompt_files::documents::service::{ReemitReport, ReemitScope};
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_users::UserRepository;

use super::grant::Grantee;

#[derive(Debug, Args)]
#[command(group = clap::ArgGroup::new("scope").required(true).multiple(true))]
pub struct ReemitArgs {
    #[arg(
        long,
        value_name = "FOLDER_ID",
        group = "scope",
        help = "Folder whose live subtree is backfilled, the folder included"
    )]
    pub folder: Option<DocumentFolderId>,

    #[arg(
        long,
        value_name = "USER",
        group = "scope",
        help = "Owner whose documents are backfilled: a user id, or the user's verified email address"
    )]
    pub owner: Option<Grantee>,

    #[arg(
        long,
        default_value_t = 100,
        value_parser = clap::value_parser!(u32).range(1..=10_000),
        help = "Most events to emit (or, with --dry-run, to report)"
    )]
    pub limit: u32,

    #[arg(long, help = "Report what would be emitted and write nothing")]
    pub dry_run: bool,
}

#[derive(Debug, Serialize)]
struct ReemitRow {
    scanned: u64,
    skipped: u64,
    emitted: u64,
    would_emit: u64,
}

impl From<ReemitReport> for ReemitRow {
    fn from(report: ReemitReport) -> Self {
        Self {
            scanned: report.scanned,
            skipped: report.skipped,
            emitted: report.emitted,
            would_emit: report.would_emit,
        }
    }
}

pub async fn execute(
    args: &ReemitArgs,
    operator: &UserId,
    handles: &DocumentsHandles,
    users: &UserRepository,
    ledger: Option<DynCaptureLedger>,
) -> Result<CommandOutput> {
    let Some(ledger) = ledger else {
        bail!(
            "this server has no brain, so nothing reads document.revision.landed; nothing was emitted"
        );
    };
    let Some(service) = handles.service.clone() else {
        bail!("the document store is disabled on this installation (files.documents.enabled)");
    };
    let owner = match &args.owner {
        Some(owner) => Some(resolve_owner(owner, users).await?),
        None => None,
    };
    let scope = ReemitScope {
        folder: args.folder.clone(),
        owner,
        limit: args.limit,
        dry_run: args.dry_run,
    };
    let report = service
        .reemit_landed(&scope, ledger.as_ref(), operator)
        .await?;
    Ok(CommandOutput::table_of(
        vec!["scanned", "skipped", "emitted", "would_emit"],
        &[ReemitRow::from(report)],
    ))
}

async fn resolve_owner(owner: &Grantee, users: &UserRepository) -> Result<UserId> {
    match owner {
        Grantee::Id(id) => Ok(id.clone()),
        Grantee::Email(email) => users
            .find_listed_by_verified_email(email.as_str())
            .await?
            .map(|user| user.id)
            .ok_or_else(|| anyhow!("no active user has the verified email {email}")),
    }
}
