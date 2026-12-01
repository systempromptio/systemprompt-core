//! Download progress and cancellation.
//!
//! The progress callback is a plain `Fn`, so a caller on an async task can
//! forward every report to a channel with [`forward_to`] and read it elsewhere.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Bytes received so far against the size the manifest advertised.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DownloadProgress {
    pub received: u64,
    pub total: u64,
}

impl DownloadProgress {
    #[must_use]
    pub fn fraction(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        let f = self.received as f64 / self.total as f64;
        f.clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn percent(&self) -> u8 {
        (self.fraction() * 100.0) as u8
    }
}

pub fn forward_to(
    sender: tokio::sync::watch::Sender<DownloadProgress>,
) -> impl Fn(DownloadProgress) + Send + Sync {
    move |progress| sender.send_modify(|slot| *slot = progress)
}

/// What a caller watches a download through: the flag that stops it and the
/// callback each received chunk reports to.
#[derive(Clone, Copy)]
pub struct Watch<'a> {
    pub cancel: &'a Cancel,
    pub on_progress: &'a (dyn Fn(DownloadProgress) + Send + Sync),
}

impl std::fmt::Debug for Watch<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch")
            .field("cancel", self.cancel)
            .finish_non_exhaustive()
    }
}

/// A shared flag that stops a download at the next chunk. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}
