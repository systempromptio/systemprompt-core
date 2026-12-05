//! `admin documents grant` command: an operator grants a user access to a
//! document or folder, one grant from flags or many from a TSV file.
//!
//! The target must exist outside the trash and its owner must be an active
//! user. The grantee is named by user id, or by an email address equal to one
//! active user's verified address; no prefix and no unverified address
//! resolves. The level is `view`, `comment` or `edit`: `share` and `own`
//! cannot be named. Every grant is reported on its own line, and the command
//! fails when any grant failed; the others still apply. The sibling `apply`
//! module applies a grant and `batch` reads a TSV file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::{Result, anyhow, bail};
use clap::{Args, ValueEnum};
use serde::Serialize;
use systemprompt_extension::cli::{CommandError, CommandOutput};
use systemprompt_files::documents::DocumentsHandles;
use systemprompt_files::documents::models::GrantTarget;
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_identifiers::{DocumentFolderId, DocumentId, Email, TraceId, UserId};
use systemprompt_models::documents::AccessLevel;
use systemprompt_users::UserRepository;

use super::apply::{Operator, Outcome};
use super::batch;
use super::error::GrantFailure;

#[derive(Debug, Args)]
pub struct GrantArgs {
    #[arg(long, value_name = "DOCUMENT_ID", help = "Document to grant access to")]
    pub document: Option<DocumentId>,

    #[arg(long, value_name = "FOLDER_ID", help = "Folder to grant access to")]
    pub folder: Option<DocumentFolderId>,

    #[arg(
        long,
        value_name = "USER",
        help = "Grantee: a user id, or the user's verified email address"
    )]
    pub to: Option<Grantee>,

    #[arg(long, value_enum, help = "Access level")]
    pub level: Option<GrantLevel>,

    #[arg(
        long,
        value_name = "PATH",
        help = "TSV of grants, one per line: target id, document|folder, user id or email, level"
    )]
    pub from_file: Option<PathBuf>,
}

/// A level an operator may grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GrantLevel {
    View,
    Comment,
    Edit,
}

impl GrantLevel {
    pub const fn access(self) -> AccessLevel {
        match self {
            Self::View => AccessLevel::View,
            Self::Comment => AccessLevel::Comment,
            Self::Edit => AccessLevel::Edit,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Comment => "comment",
            Self::Edit => "edit",
        }
    }

    pub(super) fn parse(raw: &str) -> Result<Self, GrantFailure> {
        match raw {
            "view" => Ok(Self::View),
            "comment" => Ok(Self::Comment),
            "edit" => Ok(Self::Edit),
            _ => Err(GrantFailure::Level),
        }
    }
}

/// The user a grant names: by id, or by verified email address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grantee {
    Id(UserId),
    Email(Email),
}

impl FromStr for Grantee {
    type Err = IdValidationError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        if raw.contains('@') {
            Email::try_new(raw).map(Self::Email)
        } else {
            UserId::try_new(raw).map(Self::Id)
        }
    }
}

impl fmt::Display for Grantee {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => f.write_str(id.as_str()),
            Self::Email(email) => f.write_str(email.as_str()),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct GrantLine {
    pub(super) line: usize,
    pub(super) target: GrantTarget,
    pub(super) grantee: Grantee,
    pub(super) level: GrantLevel,
}

#[derive(Debug, Serialize)]
pub(super) struct GrantRow {
    line: usize,
    target: String,
    kind: &'static str,
    grantee: String,
    level: &'static str,
    outcome: &'static str,
    detail: String,
}

impl GrantRow {
    fn of(line: &GrantLine, outcome: Result<Outcome, GrantFailure>) -> Self {
        let (target, kind) = match &line.target {
            GrantTarget::Document(id) => (id.as_str().to_owned(), batch::DOCUMENT_KIND),
            GrantTarget::Folder(id) => (id.as_str().to_owned(), batch::FOLDER_KIND),
        };
        let (outcome, detail) = match outcome {
            Ok(outcome) => (outcome.as_str(), String::new()),
            Err(failure) => (Outcome::FAILED, failure.to_string()),
        };
        Self {
            line: line.line,
            target,
            kind,
            grantee: line.grantee.to_string(),
            level: line.level.as_str(),
            outcome,
            detail,
        }
    }

    pub(super) fn unparsed(line: usize, failure: &GrantFailure) -> Self {
        Self {
            line,
            target: String::new(),
            kind: "",
            grantee: String::new(),
            level: "",
            outcome: Outcome::FAILED,
            detail: failure.to_string(),
        }
    }
}

pub async fn execute(
    args: &GrantArgs,
    operator: &UserId,
    handles: &DocumentsHandles,
    users: &UserRepository,
) -> Result<CommandOutput> {
    let lines = grant_lines(args).await?;
    let operator = Operator::new(handles, users, operator, TraceId::generate());
    let mut rows = Vec::with_capacity(lines.len());
    for line in lines {
        rows.push(match line {
            Ok(line) => GrantRow::of(&line, operator.apply(&line).await),
            Err(row) => row,
        });
    }
    let failed = rows
        .iter()
        .filter(|row| row.outcome == Outcome::FAILED)
        .count();
    let output = CommandOutput::table_of(
        vec![
            "line", "target", "kind", "grantee", "level", "outcome", "detail",
        ],
        &rows,
    );
    if failed > 0 {
        return Err(anyhow::Error::new(
            CommandError::new(anyhow!("{failed} of {} grants failed", rows.len()))
                .with_output(output),
        ));
    }
    Ok(output)
}

async fn grant_lines(args: &GrantArgs) -> Result<Vec<Result<GrantLine, GrantRow>>> {
    if let Some(path) = &args.from_file {
        let flagged = args.document.is_some()
            || args.folder.is_some()
            || args.to.is_some()
            || args.level.is_some();
        if flagged {
            bail!("--from-file takes no --document, --folder, --to or --level");
        }
        return batch::read(path).await;
    }
    let target = match (&args.document, &args.folder) {
        (Some(id), None) => GrantTarget::Document(id.clone()),
        (None, Some(id)) => GrantTarget::Folder(id.clone()),
        (Some(_), Some(_)) | (None, None) => {
            bail!("name exactly one of --document or --folder, or pass --from-file")
        },
    };
    let grantee = args
        .to
        .clone()
        .ok_or_else(|| anyhow!("--to is required with --document or --folder"))?;
    let level = args
        .level
        .ok_or_else(|| anyhow!("--level is required with --document or --folder"))?;
    Ok(vec![Ok(GrantLine {
        line: 1,
        target,
        grantee,
        level,
    })])
}
