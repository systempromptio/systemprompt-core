//! The principal the kernel's gateway verifier attached to a request.
//!
//! The kernel inserts a [`GatewayPrincipal`] as a request extension only on
//! routes admitted under a gateway-route conferral, after its verifier has
//! accepted the bearer. A handler extracts it with
//! `Extension<GatewayPrincipal>` and hands it to the caller-bound views
//! conferred on `gateway-http`, which read and write only that principal's
//! rows. A principal names a device only when the request also presented an
//! `sp_device_` credential that [`DeviceCredentials`] verified as one of the
//! same user's enrolled devices; a header or body field the caller chooses
//! never sets it. Nothing outside the kernel's verifier builds one: the one
//! constructor is hidden, and `lint-hidden-constructors` refuses a call to it
//! anywhere in core but the API's bridge credential check. Every API that
//! takes a principal is a sealed or conferred view no install resolves, so an
//! install that forges one reaches nothing with it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;
use std::sync::Arc;

use systemprompt_identifiers::{DeviceId, UserId};
use systemprompt_models::feedback::receipts::AuthenticatedConsumerDevice;
use systemprompt_traits::{BoxedSource, RepositoryError};

/// The catalog credential names a gateway principal stored a personal key for.
///
/// Nothing else: no key material, no write, no other
/// principal. The `ai` member provides it sealed; the kernel's bridge
/// profile reads it. Held as `Arc<dyn PersonalCredentialNames>`, hence
/// `#[async_trait]`.
#[async_trait::async_trait]
pub trait PersonalCredentialNames: Send + Sync {
    async fn credential_names(
        &self,
        caller: &GatewayPrincipal,
    ) -> Result<BTreeSet<String>, RepositoryError>;
}

pub type DynPersonalCredentialNames = Arc<dyn PersonalCredentialNames>;

/// The check of an enrolled device's `sp_device_` consumer credential.
///
/// `Ok(None)` is a credential no active device holds. The `marketplace`
/// member provides it sealed; the kernel's gateway verifier reads it. Held as
/// `Arc<dyn DeviceCredentials>`, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait DeviceCredentials: Send + Sync {
    async fn verify_device(
        &self,
        credential: &str,
    ) -> Result<Option<AuthenticatedConsumerDevice>, RepositoryError>;
}

pub type DynDeviceCredentials = Arc<dyn DeviceCredentials>;

/// The account an opaque bearer credential of a member's own kind belongs to.
///
/// `Ok(None)` is a credential of another kind, or one the member does not
/// accept. The member that issues such a credential provides this sealed, and
/// the kernel's restricted-role gate reads it: a credential no such view knows
/// cannot be confined. The relay provides it for its phones' credentials. Held
/// as `Arc<dyn CredentialAccounts>`, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait CredentialAccounts: Send + Sync {
    async fn account_of(&self, credential: &str) -> Result<Option<UserId>, BoxedSource>;
}

pub type DynCredentialAccounts = Arc<dyn CredentialAccounts>;

/// The gateway principal the kernel's gateway verifier attached to a
/// conferred gateway route's request.
#[derive(Debug, Clone)]
pub struct GatewayPrincipal {
    user_id: UserId,
    device_id: Option<DeviceId>,
}

impl GatewayPrincipal {
    #[must_use]
    pub const fn user_id(&self) -> &UserId {
        &self.user_id
    }

    #[must_use]
    pub const fn device_id(&self) -> Option<&DeviceId> {
        self.device_id.as_ref()
    }

    #[doc(hidden)]
    #[must_use]
    pub const fn __from_kernel(user_id: UserId, device_id: Option<DeviceId>) -> Self {
        Self { user_id, device_id }
    }
}
