//! [`RemoteStartError`] and [`RemoteRunError`]: why a `Remote` session did not
//! start, and why its pump stopped early; [`RoleNotRevoked`]: a finished
//! role whose credentials are still live.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;

use systemprompt_identifiers::error::IdValidationError;
use systemprompt_models::sessions::{ModeUnavailable, RemoteIsolation};
use systemprompt_traits::{BoxedSource, RepositoryError};
use thiserror::Error;

use super::choice::ChoiceRefused;
use crate::sessions::SessionsError;

/// Why a `Remote` session was refused before its role ran. An isolation level
/// this node cannot start is refused, never replaced by a weaker one.
#[derive(Debug, Error)]
pub enum RemoteStartError {
    #[error("the Remote mode is unavailable: {0:?}")]
    ModeUnavailable(ModeUnavailable),

    #[error("isolation level {isolation:?} cannot start on this node: {reason:?}")]
    IsolationUnavailable {
        isolation: RemoteIsolation,
        reason: ModeUnavailable,
    },

    #[error(
        "the caller already holds {active} Remote sessions and the per-user limit is {limit}; end one to start another"
    )]
    UserAtLimit { active: i64, limit: u32 },

    #[error("this node already runs {limit} Remote sessions, the per-node limit")]
    NodeAtLimit { limit: u32 },

    #[error("no remote runtime is configured on this node")]
    RuntimeUnavailable,

    #[error("the session's turn has ended and it is no longer running")]
    NotRunning,

    #[error("another node keeps this released session's state")]
    OtherNode,

    #[error("the node that ran this session no longer holds its state")]
    StateLost,

    #[error("an uploaded bundle is not a workspace this node provisions")]
    WorkspaceUnsupported,

    #[error("repository {repository:?} is not an https URL with a plain ref")]
    InvalidCheckout { repository: String },

    #[error("the repository checkout failed with {status}")]
    CheckoutFailed { status: String },

    #[error("the repository checkout did not finish within {seconds} seconds")]
    CheckoutTimedOut { seconds: u64 },

    #[error("the repository checkout grew past {limit_bytes} bytes")]
    CheckoutTooLarge { limit_bytes: u64 },

    #[error("git {found:?} cannot pin a clone to its vetted address; 2.37 or later is required")]
    GitTooOld { found: String },

    #[error("the start's choice was refused: {0}")]
    Choice(#[from] ChoiceRefused),

    #[error("the headless role did not start")]
    Launch(#[source] BoxedSource),

    #[error("workspace I/O failed: {0}")]
    Io(#[from] io::Error),

    #[error("session record: {0}")]
    Sessions(#[from] SessionsError),
}

/// A finished role whose credentials were not revoked: the pump keeps its
/// data root, so the start-up sweep revokes them.
#[derive(Debug, Error)]
#[error("the remote role's credentials were not revoked")]
pub struct RoleNotRevoked(#[source] pub BoxedSource);

/// Why a running session's pump stopped before the role said how it ended.
#[derive(Debug, Error)]
pub enum RemoteRunError {
    #[error("the role's streams failed: {0}")]
    Io(#[from] io::Error),

    #[error("a control line could not be encoded: {0}")]
    Json(#[from] serde_json::Error),

    #[error("a held call names an invalid tool: {0}")]
    Id(#[from] IdValidationError),

    #[error("the approval store refused the held call: {0}")]
    Approval(#[from] RepositoryError),

    #[error("session record: {0}")]
    Sessions(#[from] SessionsError),
}
