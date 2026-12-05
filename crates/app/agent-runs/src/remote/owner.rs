//! The instance's hold on one `Remote` session's directory for as long as it
//! runs the session: the liveness the start-up sweep reads.
//!
//! [`SessionOwner::probe`] tries the lock without waiting: `Free` holds it
//! from then on, `Held` means a live process has it.
//! [`SessionOwner::hold_within`] waits a bounded time for a holder that is
//! about to let go (the pump of a session whose turn just ended), polling.
//! [`SessionOwner::hold`] (refused when another holder has the lock) takes an
//! exclusive advisory lock on
//! `<session root>/owner.lock` before the workspace is provisioned, and the
//! session's pump keeps it until the role has ended and its data root is
//! removed. The lock lives on the open file, so it is released exactly when
//! the process that holds it ends, however it ends, and no clock is read: a
//! stepped clock changes nothing, and a second process sharing the sessions
//! root sees the first one's sessions as held. The file sits in the session
//! root, which only the instance writes, never in the role's data root, so a
//! role cannot remove it or take the lock itself; the descriptor is opened
//! close-on-exec, so the role started from this process never inherits it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Error, ErrorKind};
use std::time::Duration;

use super::workspace::SessionDirs;

const HOLD_POLL: Duration = Duration::from_millis(50);

/// The held lock on one session's directory; released when dropped.
#[derive(Debug)]
pub struct SessionOwner {
    _held: File,
}

/// Whether a live process holds a session's directory.
#[derive(Debug)]
pub enum SessionLiveness {
    Held,
    Free(SessionOwner),
}

impl SessionOwner {
    pub fn hold(dirs: &SessionDirs) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dirs.root)?;
        match Self::probe(dirs)? {
            SessionLiveness::Free(owner) => Ok(owner),
            SessionLiveness::Held => Err(Error::new(
                ErrorKind::WouldBlock,
                "another process holds this session's directory",
            )),
        }
    }

    pub async fn hold_within(dirs: &SessionDirs, wait: Duration) -> std::io::Result<Self> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            match Self::hold(dirs) {
                Err(error)
                    if error.kind() == ErrorKind::WouldBlock
                        && tokio::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(HOLD_POLL).await;
                },
                held => return held,
            }
        }
    }

    pub fn probe(dirs: &SessionDirs) -> std::io::Result<SessionLiveness> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dirs.owner_lock())?;
        match file.try_lock() {
            Ok(()) => Ok(SessionLiveness::Free(Self { _held: file })),
            Err(TryLockError::WouldBlock) => Ok(SessionLiveness::Held),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }
}
