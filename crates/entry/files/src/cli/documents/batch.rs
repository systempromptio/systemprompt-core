//! The TSV file `admin documents grant --from-file` reads.
//!
//! A line is `target id<TAB>document|folder<TAB>user id or email<TAB>level`;
//! blank lines and lines starting with `#` are skipped. The command reads the
//! one regular file it is named and nothing else. The path is checked before
//! it is opened, so a named pipe is never opened, and the open handle's own
//! metadata then decides whether it is a regular file within the size bound,
//! so a path swapped between the check and the open is still refused. A file
//! over 1 MiB or with more than 10 000 grant lines is refused before any grant
//! is tried. A line
//! over 1024 bytes, or one that does not parse, is reported failed by its line
//! number, and none of its text is echoed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use anyhow::{Context, Result, bail};
use systemprompt_files::documents::models::GrantTarget;
use systemprompt_identifiers::{DocumentFolderId, DocumentId};
use tokio::io::AsyncReadExt;

use super::error::GrantFailure;
use super::grant::{GrantLevel, GrantLine, GrantRow, Grantee};

const MAX_FILE_BYTES: usize = 1 << 20;
const MAX_GRANT_LINES: usize = 10_000;
const MAX_LINE_BYTES: usize = 1024;
const MAX_FILE_LEN: u64 = 1 << 20;
const READ_LIMIT: u64 = MAX_FILE_LEN + 1;

pub(super) const DOCUMENT_KIND: &str = "document";
pub(super) const FOLDER_KIND: &str = "folder";

pub(super) async fn read(path: &Path) -> Result<Vec<Result<GrantLine, GrantRow>>> {
    let metadata = tokio::fs::metadata(path)
        .await
        .with_context(|| format!("failed to read {}", path.display()))?;
    if !metadata.is_file() {
        bail!("{} is not a regular file", path.display());
    }
    let file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("failed to open {}", path.display()))?;
    let opened = file
        .metadata()
        .await
        .with_context(|| format!("failed to read {}", path.display()))?;
    if !opened.is_file() {
        bail!("{} is not a regular file", path.display());
    }
    if opened.len() > MAX_FILE_LEN {
        bail!("{} is larger than {MAX_FILE_BYTES} bytes", path.display());
    }
    let mut text = String::new();
    file.take(READ_LIMIT)
        .read_to_string(&mut text)
        .await
        .with_context(|| format!("failed to read {} as UTF-8 text", path.display()))?;
    if text.len() > MAX_FILE_BYTES {
        bail!("{} is larger than {MAX_FILE_BYTES} bytes", path.display());
    }
    parse(&text)
}

fn parse(text: &str) -> Result<Vec<Result<GrantLine, GrantRow>>> {
    let lines: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .map(|(index, raw)| (index + 1, raw.trim()))
        .filter(|(_, trimmed)| !trimmed.is_empty() && !trimmed.starts_with('#'))
        .collect();
    if lines.len() > MAX_GRANT_LINES {
        bail!(
            "the file holds {} grant lines; at most {MAX_GRANT_LINES} are read in one run",
            lines.len()
        );
    }
    let mut parsed = Vec::with_capacity(lines.len());
    for (line, trimmed) in lines {
        parsed.push(match parse_line(line, trimmed) {
            Ok(grant) => Ok(grant),
            Err(failure) => Err(GrantRow::unparsed(line, &failure)),
        });
    }
    Ok(parsed)
}

fn parse_line(line: usize, trimmed: &str) -> Result<GrantLine, GrantFailure> {
    if trimmed.len() > MAX_LINE_BYTES {
        return Err(GrantFailure::LineTooLong {
            max: MAX_LINE_BYTES,
        });
    }
    let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
    let [target, kind, grantee, level] = fields.as_slice() else {
        return Err(GrantFailure::Fields {
            found: fields.len(),
        });
    };
    Ok(GrantLine {
        line,
        target: target_of(kind, target)?,
        grantee: grantee
            .parse::<Grantee>()
            .map_err(|source| GrantFailure::Id {
                field: "grantee",
                source,
            })?,
        level: GrantLevel::parse(level)?,
    })
}

fn target_of(kind: &str, raw: &str) -> Result<GrantTarget, GrantFailure> {
    match kind {
        DOCUMENT_KIND => DocumentId::try_new(raw)
            .map(GrantTarget::Document)
            .map_err(|source| GrantFailure::Id {
                field: "document id",
                source,
            }),
        FOLDER_KIND => DocumentFolderId::try_new(raw)
            .map(GrantTarget::Folder)
            .map_err(|source| GrantFailure::Id {
                field: "folder id",
                source,
            }),
        _ => Err(GrantFailure::Kind),
    }
}
