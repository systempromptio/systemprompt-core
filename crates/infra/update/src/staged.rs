//! The record of a release that has been installed over the running one but
//! is not yet running.
//!
//! The record names the program file the install wrote and that file's
//! SHA-256: a record whose program file no longer hashes to the recorded
//! digest (replaced, reverted or removed by hand) is not honoured. Where the
//! record is kept, and who may clear it, is the product's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::fsutil::hex_encode;
use crate::status::is_newer;

const HASH_CHUNK: usize = 64 * 1024;

/// A release installed on disk that the running process has not started yet.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StagedUpdate {
    pub version: String,
    pub program: PathBuf,
    pub sha256: String,
}

pub fn hash_program(program: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(program)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; HASH_CHUNK];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
    Ok(hex_encode(&hasher.finalize()))
}

#[must_use]
pub fn on_disk(staged: &StagedUpdate) -> bool {
    match hash_program(&staged.program) {
        Ok(actual) if actual == staged.sha256 => true,
        Ok(_) => {
            tracing::info!(
                staged = %staged.version,
                program = %staged.program.display(),
                "update: the installed program no longer matches the staged release; ignoring the record"
            );
            false
        },
        Err(e) => {
            tracing::info!(
                error = %e,
                staged = %staged.version,
                program = %staged.program.display(),
                "update: the staged program file cannot be read; ignoring the record"
            );
            false
        },
    }
}

#[must_use]
pub fn is_pending(staged: &StagedUpdate, running: &str) -> bool {
    is_newer(&staged.version, running) && on_disk(staged)
}
