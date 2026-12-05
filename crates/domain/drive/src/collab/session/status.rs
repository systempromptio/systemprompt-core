//! The state a live session reports about itself, one per state; the host
//! words it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// What the session reports: the web workspace's status states, typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CollabStatus {
    Connecting,
    Saved,
    Saving,
    Unsaved,
    Contended,
    CatchingUp,
    Reconnecting,
    Offline { waiting: usize },
    Refused,
    AccessChanged,
    Revoked,
    Unavailable,
    ReadOnly,
    CommentOnly,
}
