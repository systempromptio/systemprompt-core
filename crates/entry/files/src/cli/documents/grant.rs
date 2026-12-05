//! `admin documents grant` command: an operator grants a user access to a
//! document or folder, one grant from flags or many from a TSV file.
//!
//! Each grant runs through `DocumentService::share`, the path a person's
//! share takes, so the grant audit row and the `document.shared` event are
//! written exactly as for an interactive share. The operator holds no level
//! on the target, so the share acts as the target's owner, who holds `own`,
//! inside a `DocumentActor::System` scope named `OPERATOR_ACTOR`: the
//! grant's `granted_by` is the owner and the authz audit records a job actor
//! of that name acting for the owner. The scope is set only here, so the
//! refusal of a share from an agent session stands. An owner who is not an
//! active user fails the grant. A user grant that already holds the requested
//! level and has not expired is left as it is and reported `unchanged`.
//!
//! A TSV line is `target id<TAB>document|folder<TAB>user id or email<TAB>level`;
//! blank lines and lines starting with `#` are skipped. Every line is tried;
//! after reporting each one the command fails when any line failed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use chrono::Utc;
use clap::Args;
use serde::Serialize;
use systemprompt_documents::{USER_SUBJECT_KIND, subject_display};
use systemprompt_extension::cli::{CommandError, CommandOutput};
use systemprompt_files::documents::DocumentsHandles;
use systemprompt_files::documents::agents::{DocumentActor, act_as};
use systemprompt_files::documents::models::GrantTarget;
use systemprompt_files::documents::service::ShareRequest;
use systemprompt_identifiers::{DocumentFolderId, DocumentId, TraceId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::AccessLevel;
use systemprompt_traits::AuthUser;
use systemprompt_users::UserRepository;

const OPERATOR_ACTOR: &str = "admin documents grant";

const DOCUMENT_KIND: &str = "document";
const FOLDER_KIND: &str = "folder";
const GRANTED: &str = "granted";
const UNCHANGED: &str = "unchanged";
const FAILED: &str = "failed";

#[derive(Debug, Args)]
pub struct GrantArgs {
    #[arg(long, value_name = "DOCUMENT_ID", help = "Document to grant access to")]
    pub document: Option<String>,

    #[arg(long, value_name = "FOLDER_ID", help = "Folder to grant access to")]
    pub folder: Option<String>,

    #[arg(long, value_name = "USER", help = "Grantee: a user id or an email address")]
    pub to: Option<String>,

    #[arg(long, help = "Access level: view, comment or edit")]
    pub level: Option<String>,

    #[arg(
        long,
        value_name = "PATH",
        help = "TSV of grants, one per line: target id, document|folder, user id or email, level"
    )]
    pub from_file: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct GrantLine {
    line: usize,
    target: String,
    kind: String,
    grantee: String,
    level: String,
}

#[derive(Debug, Serialize)]
struct GrantResult {
    line: usize,
    target: String,
    kind: String,
    grantee: String,
    level: String,
    outcome: &'static str,
    detail: String,
}

impl GrantResult {
    fn of(line: &GrantLine, outcome: &'static str, detail: String) -> Self {
        Self {
            line: line.line,
            target: line.target.clone(),
            kind: line.kind.clone(),
            grantee: line.grantee.clone(),
            level: line.level.clone(),
            outcome,
            detail,
        }
    }

    fn malformed(line: usize, text: &str, detail: String) -> Self {
        Self {
            line,
            target: text.to_owned(),
            kind: String::new(),
            grantee: String::new(),
            level: String::new(),
            outcome: FAILED,
            detail,
        }
    }
}

pub(super) async fn execute(
    args: &GrantArgs,
    handles: &DocumentsHandles,
    users: &UserRepository,
) -> Result<CommandOutput> {
    let lines = grant_lines(args).await?;
    let operator = Operator {
        handles,
        users,
        trace: TraceId::generate(),
    };
    let mut results = Vec::with_capacity(lines.len());
    for line in lines {
        results.push(match line {
            Ok(line) => operator.apply(&line).await,
            Err(malformed) => malformed,
        });
    }
    let failed = results.iter().filter(|result| result.outcome == FAILED).count();
    let output = CommandOutput::table_of(
        vec!["line", "target", "kind", "grantee", "level", "outcome", "detail"],
        &results,
    );
    if failed > 0 {
        return Err(anyhow::Error::new(
            CommandError::new(anyhow!("{failed} of {} grants failed", results.len()))
                .with_output(output),
        ));
    }
    Ok(output)
}

async fn grant_lines(args: &GrantArgs) -> Result<Vec<Result<GrantLine, GrantResult>>> {
    if let Some(path) = &args.from_file {
        let flagged = args.document.is_some()
            || args.folder.is_some()
            || args.to.is_some()
            || args.level.is_some();
        if flagged {
            bail!("--from-file takes no --document, --folder, --to or --level");
        }
        let text = tokio::fs::read_to_string(path)
            .await
            .with_context(|| format!("failed to read {}", path.display()))?;
        return Ok(parse_tsv(&text));
    }
    let (target, kind) = match (&args.document, &args.folder) {
        (Some(id), None) => (id.clone(), DOCUMENT_KIND),
        (None, Some(id)) => (id.clone(), FOLDER_KIND),
        _ => bail!("name exactly one of --document or --folder, or pass --from-file"),
    };
    let grantee = args
        .to
        .clone()
        .ok_or_else(|| anyhow!("--to is required with --document or --folder"))?;
    let level = args
        .level
        .clone()
        .ok_or_else(|| anyhow!("--level is required with --document or --folder"))?;
    Ok(vec![Ok(GrantLine {
        line: 1,
        target,
        kind: kind.to_owned(),
        grantee,
        level,
    })])
}

fn parse_tsv(text: &str) -> Vec<Result<GrantLine, GrantResult>> {
    text.lines()
        .enumerate()
        .filter_map(|(index, raw)| {
            let line = index + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
            Some(match fields.as_slice() {
                [target, kind, grantee, level] => Ok(GrantLine {
                    line,
                    target: (*target).to_owned(),
                    kind: (*kind).to_owned(),
                    grantee: (*grantee).to_owned(),
                    level: (*level).to_owned(),
                }),
                _ => Err(GrantResult::malformed(
                    line,
                    trimmed,
                    format!("expected 4 tab-separated fields, found {}", fields.len()),
                )),
            })
        })
        .collect()
}

fn grant_level(raw: &str) -> Result<AccessLevel> {
    match raw {
        "view" => Ok(AccessLevel::View),
        "comment" => Ok(AccessLevel::Comment),
        "edit" => Ok(AccessLevel::Edit),
        other => bail!("level must be view, comment or edit, not {other:?}"),
    }
}

fn grant_target(kind: &str, raw: &str) -> Result<GrantTarget> {
    match kind {
        DOCUMENT_KIND => Ok(GrantTarget::Document(
            DocumentId::try_new(raw).with_context(|| format!("invalid document id {raw:?}"))?,
        )),
        FOLDER_KIND => Ok(GrantTarget::Folder(
            DocumentFolderId::try_new(raw).with_context(|| format!("invalid folder id {raw:?}"))?,
        )),
        other => bail!("target kind must be document or folder, not {other:?}"),
    }
}

struct Operator<'a> {
    handles: &'a DocumentsHandles,
    users: &'a UserRepository,
    trace: TraceId,
}

impl Operator<'_> {
    async fn apply(&self, line: &GrantLine) -> GrantResult {
        match self.grant(line).await {
            Ok(outcome) => GrantResult::of(line, outcome, String::new()),
            Err(error) => GrantResult::of(line, FAILED, format!("{error:#}")),
        }
    }

    async fn grant(&self, line: &GrantLine) -> Result<&'static str> {
        let level = grant_level(&line.level)?;
        let target = grant_target(&line.kind, &line.target)?;
        let service = self.handles.service.clone().ok_or_else(|| {
            anyhow!("the document store is disabled on this installation (files.documents.enabled)")
        })?;
        let owner = self.owner(&target).await?;
        let grantee = self.grantee(&line.grantee).await?;
        act_as(DocumentActor::system(OPERATOR_ACTOR), async {
            let held = service.grants(&owner, &target, &self.trace).await?;
            let now = Utc::now();
            if held.iter().any(|grant| {
                grant.subject_kind == USER_SUBJECT_KIND
                    && grant.subject_value == grantee.as_str()
                    && grant.access_level == level
                    && !grant.is_expired(now)
            }) {
                return Ok(UNCHANGED);
            }
            let display = subject_display(self.users, USER_SUBJECT_KIND, grantee.as_str()).await?;
            let request = ShareRequest {
                target: target.clone(),
                subject_kind: USER_SUBJECT_KIND.to_owned(),
                subject_value: grantee.as_str().to_owned(),
                subject_display: Some(display),
                level,
                valid_until: None,
                message: None,
                via_agent: None,
            };
            service.share(&owner, request, &self.trace).await?;
            Ok::<&'static str, anyhow::Error>(GRANTED)
        })
        .await
    }

    async fn owner(&self, target: &GrantTarget) -> Result<AuthenticatedUser> {
        let repositories = &self.handles.repositories;
        let owner = match target {
            GrantTarget::Document(id) => {
                repositories
                    .documents
                    .find(id)
                    .await?
                    .ok_or_else(|| anyhow!("document {} not found", id.as_str()))?
                    .owner_user_id
            },
            GrantTarget::Folder(id) => {
                repositories
                    .folders
                    .find(id)
                    .await?
                    .ok_or_else(|| anyhow!("folder {} not found", id.as_str()))?
                    .owner_user_id
            },
        };
        let user = self
            .users
            .find_by_id(&owner)
            .await?
            .map(AuthUser::from)
            .filter(|user| user.is_active)
            .ok_or_else(|| {
                anyhow!(
                    "the owner {} is not an active user, so nobody can share on their behalf",
                    owner.as_str()
                )
            })?;
        Ok(AuthenticatedUser::from_provider_user(user))
    }

    async fn grantee(&self, raw: &str) -> Result<UserId> {
        let found = if raw.contains('@') {
            self.users.find_by_email(raw).await?
        } else {
            self.users.find_by_id(&UserId::new(raw)).await?
        };
        Ok(found.ok_or_else(|| anyhow!("no user {raw:?}"))?.id)
    }
}
