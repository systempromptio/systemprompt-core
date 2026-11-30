//! Whether the caller of a long-lived stream is still who the edge admitted.
//!
//! A request is authenticated once, when it starts. A stream that stays open
//! for an hour outlives that check, so its host asks again when it opens the
//! stream and while it runs: the account must still be active and the session
//! the credential belongs to must not have been revoked. The answer also says
//! what kind of account it is, which a credential does not carry.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{SessionId, UserId};

use crate::repository::BoxedSource;

/// What an attestation learned about a caller who is still live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveCaller {
    pub service_account: bool,
}

/// Re-attests the account and session behind an open stream; `None` is a
/// caller who is no longer live.
///
/// `#[async_trait]` because a host holds it as `Arc<dyn CallerLiveness>`.
#[async_trait]
pub trait CallerLiveness: Send + Sync {
    async fn attest(
        &self,
        user: &UserId,
        session: &SessionId,
    ) -> Result<Option<LiveCaller>, BoxedSource>;
}

pub type DynCallerLiveness = Arc<dyn CallerLiveness>;
