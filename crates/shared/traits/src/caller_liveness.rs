//! Whether the caller of a long-lived stream is still who the edge admitted.
//!
//! A request is authenticated once, when it starts. A stream that stays open
//! for an hour outlives that check, so its host asks again while it runs: the
//! account must still be active and the session the credential belongs to
//! must not have been revoked.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{SessionId, UserId};

use crate::repository::BoxedSource;

/// Re-attests the account and session behind an open stream.
///
/// `#[async_trait]` because a host holds it as `Arc<dyn CallerLiveness>`.
#[async_trait]
pub trait CallerLiveness: Send + Sync {
    async fn is_live(&self, user: &UserId, session: &SessionId) -> Result<bool, BoxedSource>;
}

pub type DynCallerLiveness = Arc<dyn CallerLiveness>;
