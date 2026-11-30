//! The generic password items of the app's Keychain under this app's
//! service: written (replacing any item of the same account), read, removed,
//! and all removed at once, through the safe `security-framework` bindings.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use security_framework::access_control::{ProtectionMode, SecAccessControl};
use security_framework::base::Error;
use security_framework::item::{ItemClass, ItemSearchOptions};
use security_framework::passwords::{
    PasswordOptions, delete_generic_password_options, generic_password,
    set_generic_password_options,
};
use systemprompt_device::secure::Zeroizing;

use crate::error::MobileError;

// Why: the Security framework reports `OSStatus` codes (SecBase.h) that the
// safe bindings do not name.
const ITEM_NOT_FOUND: i32 = -25300;
const NOT_AVAILABLE: i32 = -25291;
const INTERACTION_NOT_ALLOWED: i32 = -25308;

/// The app's Keychain items under one service named from the app id, so each
/// brand and channel reads only its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keychain {
    service: String,
}

impl Keychain {
    #[must_use]
    pub fn new(app_id: &str) -> Self {
        Self {
            service: format!("{app_id}.systemprompt-mobile"),
        }
    }

    fn options(&self, account: &str) -> PasswordOptions {
        PasswordOptions::new_generic_password(&self.service, account)
    }

    pub fn read(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
        match generic_password(self.options(account)) {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(error) => Err(error),
        }
    }

    // Why: the Security framework keeps an item's accessibility from when it
    // was added and an update cannot carry an access control, so a write
    // removes the item and adds it again.
    pub fn write(&self, account: &str, secret: &[u8]) -> Result<(), Error> {
        self.remove(account)?;
        let mut options = self.options(account);
        options.set_access_control(SecAccessControl::create_with_protection(
            Some(ProtectionMode::AccessibleAfterFirstUnlockThisDeviceOnly),
            0,
        )?);
        set_generic_password_options(secret, options)
    }

    pub fn remove(&self, account: &str) -> Result<(), Error> {
        absent_is_done(delete_generic_password_options(self.options(account)))
    }

    pub fn clear(&self) -> Result<(), Error> {
        absent_is_done(
            ItemSearchOptions::new()
                .class(ItemClass::generic_password())
                .service(&self.service)
                .delete(),
        )
    }
}

const fn absent_is_done(outcome: Result<(), Error>) -> Result<(), Error> {
    match outcome {
        Err(error) if error.code() == ITEM_NOT_FOUND => Ok(()),
        other => other,
    }
}

// Why: a locked device keeps the items; the Keychain is unavailable now,
// not broken.
pub(crate) const fn unavailable_now(error: &Error) -> bool {
    matches!(error.code(), NOT_AVAILABLE | INTERACTION_NOT_ALLOWED)
}

pub(super) fn refusal(error: Error) -> MobileError {
    if unavailable_now(&error) {
        tracing::warn!(
            code = error.code(),
            "the Keychain is unavailable until the device is unlocked"
        );
        MobileError::SecureStorageUnavailable
    } else {
        MobileError::internal(&error)
    }
}
