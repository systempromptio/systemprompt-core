//! The resource limits set last in the child, after the namespaces and the
//! restrictions, so they bound the program and nothing the set-up starts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;

use super::check;
use crate::environment::policy::ProcessLimits;

pub(super) fn apply(limits: &ProcessLimits) -> io::Result<()> {
    let bounds = [
        (libc::RLIMIT_NPROC, limits.processes.map(u64::from)),
        (libc::RLIMIT_AS, limits.memory_bytes),
        (libc::RLIMIT_CPU, limits.cpu_seconds),
    ];
    for (resource, bound) in bounds {
        if let Some(bound) = bound {
            let limit = libc::rlimit {
                rlim_cur: bound,
                rlim_max: bound,
            };
            // SAFETY: `limit` is a live rlimit for the call.
            check(unsafe { libc::setrlimit(resource, &raw const limit) })?;
        }
    }
    Ok(())
}
