//! The git a host-side call runs, settled once per process: the executable
//! found on the search path with every symlink resolved, its exec path
//! (where its helpers live) and the dynamic loader it names. These are the
//! only programs a confined host-side git may execute. Each must be one this
//! user cannot change (owned by root and writable by no one else, or not
//! writable by this user at all), so no session can replace one; otherwise
//! every host-side git call is refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::error::{GitUnsettled, IsolationError};
use super::{git, platform};

const ELF: &[u8; 4] = b"\x7fELF";
const INTERP: u32 = 3;

#[derive(Debug)]
pub(super) struct GitBinaries {
    pub(super) git: PathBuf,
    pub(super) exec_path: PathBuf,
    interpreter: Option<PathBuf>,
}

impl GitBinaries {
    pub(super) fn executable(&self) -> Vec<PathBuf> {
        let mut executable = vec![self.git.clone(), self.exec_path.clone()];
        executable.extend(self.interpreter.clone());
        executable
    }
}

static SETTLED: OnceLock<Result<GitBinaries, Arc<GitUnsettled>>> = OnceLock::new();

fn known(
    settled: &'static Result<GitBinaries, Arc<GitUnsettled>>,
) -> Result<&'static GitBinaries, IsolationError> {
    settled
        .as_ref()
        .map_err(|unsettled| IsolationError::GitUnsettled(Arc::clone(unsettled)))
}

// Why: Settles the binaries the first time any host-side git runs; a race
// between two first calls settles twice and keeps the first answer.
pub(super) async fn settled() -> Result<&'static GitBinaries, IsolationError> {
    if let Some(settled) = SETTLED.get() {
        return known(settled);
    }
    let answer = settle().await.map_err(Arc::new);
    known(SETTLED.get_or_init(|| answer))
}

fn canonical(path: &Path) -> Result<PathBuf, GitUnsettled> {
    std::fs::canonicalize(path).map_err(|source| GitUnsettled::Unresolved {
        path: path.to_path_buf(),
        source,
    })
}

async fn settle() -> Result<GitBinaries, GitUnsettled> {
    let found = which::which("git").map_err(GitUnsettled::NotFound)?;
    settle_at(&found).await
}

// Why: Settles the git at `found`. It is refused when this user could change
// it before it is ever run, `git --exec-path` included.
async fn settle_at(found: &Path) -> Result<GitBinaries, GitUnsettled> {
    let git = canonical(found)?;
    unchangeable(&git)?;
    let exec_path = canonical(&git::exec_path(&git).await?)?;
    let interpreter = interpreter(&git)?
        .map(|named| canonical(&named))
        .transpose()?;
    unchangeable(&exec_path)?;
    if let Some(interpreter) = &interpreter {
        unchangeable(interpreter)?;
    }
    Ok(GitBinaries {
        git,
        exec_path,
        interpreter,
    })
}

// Why: Settles the git at `found` as the first host-side call would, for the
// test crate; whether it is trusted, nothing more.
#[doc(hidden)]
pub async fn settling_git_at(found: &Path) -> Result<(), GitUnsettled> {
    settle_at(found).await.map(drop)
}

fn unchangeable(program: &Path) -> Result<(), GitUnsettled> {
    for path in std::iter::once(program).chain(program.parent()) {
        if platform::writable_by_user(path) {
            return Err(GitUnsettled::Writable {
                path: path.to_path_buf(),
            });
        }
    }
    Ok(())
}

// Why: The program interpreter a 64-bit little-endian ELF executable names in
// its PT_INTERP header, or none for a static one or a script.
fn interpreter(program: &Path) -> Result<Option<PathBuf>, GitUnsettled> {
    let bytes = std::fs::read(program).map_err(GitUnsettled::Read)?;
    if bytes.get(..4) != Some(ELF.as_slice()) {
        return Ok(None);
    }
    if bytes.get(4..6) != Some([2u8, 1].as_slice()) {
        return Err(GitUnsettled::Headers {
            reason: "it is not a 64-bit little-endian executable",
        });
    }
    let bad = || GitUnsettled::Headers {
        reason: "its program headers do not decode",
    };
    let word = |at: usize, width: usize| -> Option<usize> {
        let slice = bytes.get(at..at.checked_add(width)?)?;
        let mut value = [0u8; 8];
        value.get_mut(..width)?.copy_from_slice(slice);
        usize::try_from(u64::from_le_bytes(value)).ok()
    };
    let offset = word(0x20, 8).ok_or_else(bad)?;
    let size = word(0x36, 2).ok_or_else(bad)?;
    let count = word(0x38, 2).ok_or_else(bad)?;
    for index in 0..count {
        let header = index
            .checked_mul(size)
            .and_then(|at| at.checked_add(offset))
            .ok_or_else(bad)?;
        if word(header, 4) != usize::try_from(INTERP).ok() {
            continue;
        }
        let at = word(header + 8, 8).ok_or_else(bad)?;
        let length = word(header + 32, 8).ok_or_else(bad)?;
        let raw = bytes
            .get(at..at.checked_add(length).ok_or_else(bad)?)
            .ok_or_else(bad)?;
        let name = raw.split(|byte| *byte == 0).next().unwrap_or_default();
        let name = std::str::from_utf8(name).map_err(|_utf8| bad())?;
        return Ok(Some(PathBuf::from(name)));
    }
    Ok(None)
}
