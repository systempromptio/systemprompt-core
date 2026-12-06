//! The project-membership check the brain applies before a named project
//! takes effect.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;
use systemprompt_models::auth::RequestActor;

use super::errors::ProjectMembershipError;

/// Decides which readers, acting as an actor, are members of a project a
/// fact may be scoped to.
///
/// Injected at the composition root as `Arc<dyn ProjectMembership>`. The
/// answer holds one entry per reader, in reader order. An error, a timeout,
/// an unknown project or an answer of another length is no membership.
///
/// `#[async_trait]` keeps the trait dyn-compatible.
#[async_trait::async_trait]
pub trait ProjectMembership: Send + Sync {
    async fn members(
        &self,
        project: &str,
        readers: &[UserId],
        actor: &RequestActor,
    ) -> Result<Vec<bool>, ProjectMembershipError>;
}
