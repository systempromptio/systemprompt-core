//! `Store` for `Accounts`: every call is the accounts' own.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::Arc;

use systemprompt_device::accounts::{Accounts, AccountsError, DeviceEntry};
use systemprompt_device::client::{
    CredentialError, CredentialSource, Freshness, JwtSession, ManifestKey, SpClient,
};
use systemprompt_device::protocol::ids::{AccountId, InstallId, InstanceKey};
use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::manifest_version::ManifestVersion;

use super::Store;

impl Store for Accounts {
    type Instance = SpClient;

    fn instance(&self, account: &AccountId) -> Result<SpClient, AccountsError> {
        self.client(account)
    }

    fn credentials(&self, account: &AccountId) -> Arc<dyn CredentialSource> {
        Self::credentials(self, account)
    }

    fn renewal_gate(&self) -> Arc<tokio::sync::Mutex<()>> {
        Self::renewal_gate(self)
    }

    fn session(
        &self,
        account: &AccountId,
        freshness: Freshness,
    ) -> impl Future<Output = Result<JwtSession, CredentialError>> + Send {
        Self::session(self, account, freshness)
    }

    fn pinned_key(&self, account: &AccountId) -> Result<Option<ManifestKey>, AccountsError> {
        Self::pinned_key(self, account)
    }

    fn offer_key(&self, account: &AccountId, key: &ManifestKey) -> Result<(), AccountsError> {
        Self::offer_key(self, account, key)
    }

    fn last_applied_version(
        &self,
        account: &AccountId,
    ) -> Result<Option<ManifestVersion>, AccountsError> {
        Self::last_applied_version(self, account)
    }

    fn record_applied_version(
        &self,
        account: &AccountId,
        version: &ManifestVersion,
    ) -> Result<(), AccountsError> {
        Self::record_applied_version(self, account, version)
    }

    fn user_id(&self, account: &AccountId) -> Result<Option<UserId>, AccountsError> {
        Self::user_id(self, account)
    }

    fn instance_key(&self, account: &AccountId) -> Result<InstanceKey, AccountsError> {
        Self::instance_key(self, account)
    }

    fn install_id(&self) -> InstallId {
        Self::install_id(self)
    }

    fn device(&self, account: &AccountId) -> Result<Option<DeviceEntry>, AccountsError> {
        Self::device(self, account)
    }

    fn set_device(&self, account: &AccountId, device: &DeviceEntry) -> Result<(), AccountsError> {
        Self::set_device(self, account, device)
    }

    fn forget_device(&self, account: &AccountId) -> Result<(), AccountsError> {
        Self::forget_device(self, account)
    }

    fn outbox(&self, account: &AccountId) -> Result<Option<String>, AccountsError> {
        Self::outbox(self, account)
    }

    fn set_outbox(
        &self,
        account: &AccountId,
        pointer: Option<String>,
    ) -> Result<(), AccountsError> {
        Self::set_outbox(self, account, pointer)
    }
}
