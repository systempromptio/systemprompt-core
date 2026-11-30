//! The system directories a Remote role may read, named by what they resolve
//! to.
//!
//! The sandbox opens every root without following a symlink, and on a
//! merged-`/usr` host `/lib`, `/bin` and `/sbin` are symlinks into `/usr`, so
//! each directory is settled first and listed once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent_runs::RemoteStartError;
use systemprompt_models::sessions::AbsolutePath;

use super::absolute;

const SYSTEM_READ_ROOTS: [&str; 8] = [
    "/usr", "/lib", "/lib64", "/bin", "/sbin", "/etc", "/dev", "/proc",
];

pub(super) fn system() -> Result<Vec<AbsolutePath>, RemoteStartError> {
    let mut readable: Vec<AbsolutePath> = Vec::new();
    for settled in SYSTEM_READ_ROOTS
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
    {
        let settled = absolute(&settled)?;
        if !readable.contains(&settled) {
            readable.push(settled);
        }
    }
    Ok(readable)
}
