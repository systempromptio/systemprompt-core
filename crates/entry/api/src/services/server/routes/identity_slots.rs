//! The boot check on the slot the `identity-http` member's routes read.
//!
//! When `identity-http` is admitted, boot is refused with a typed
//! [`IdentityMountError`] if the SSO providers are absent or were built by any
//! member other than `identity`, the slot's opener. They are read by type from
//! the unscoped kernel state, so their provider is checked rather than
//! assumed: an install member cannot stand in for them. Without
//! `identity-http` nothing is checked.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::MissingDependency;
use systemprompt_identifiers::ExtensionId;
use systemprompt_oauth_issuance::contract::SsoProviders;
use systemprompt_provider_contracts::DependencyProvider;

use super::RouteMountError;
use super::mount_ctx::MountCtx;
use crate::routes::gateway::provided_by;

const IDENTITY_HTTP: &str = "identity-http";

const SSO_SLOT_OWNER: &str = "identity";

#[derive(Debug, thiserror::Error)]
pub(crate) enum IdentityMountError {
    #[error("identity-http is admitted but the SSO slot was never built")]
    MissingSsoSlot(#[source] MissingDependency),
    #[error("the SSO providers are built by {provider}, not the identity member")]
    ForeignSsoSlot { provider: DependencyProvider },
}

pub(super) fn check_identity_slots(mount: &MountCtx<'_>) -> Result<(), RouteMountError> {
    let kernel = mount.composed.kernel;
    let admitted = mount
        .composed
        .admitted
        .built()
        .standing_of(&ExtensionId::new(IDENTITY_HTTP))
        .is_some();
    if !admitted {
        return Ok(());
    }
    let refused = |source: IdentityMountError| RouteMountError::initialization("identity", source);
    kernel
        .resolved()
        .get::<Arc<SsoProviders>>()
        .map_err(|source| refused(IdentityMountError::MissingSsoSlot(source)))?;
    provided_by::<Arc<SsoProviders>>(kernel, SSO_SLOT_OWNER)
        .map_err(|provider| refused(IdentityMountError::ForeignSsoSlot { provider }))?;
    Ok(())
}
