//! Generic password items of the app's Keychain addressed by
//! `(service, account)`: set (created or replaced), added only when absent,
//! read and removed, and the Security framework result codes that mean "no
//! such item", "already there" or "the device is locked".
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;

use core_foundation::data::CFData;
use security_framework::base::Error;
use security_framework::item::{ItemAddOptions, ItemAddValue, ItemClass};
use security_framework::passwords::{
    delete_generic_password, generic_password, set_generic_password,
};
use security_framework::passwords_options::PasswordOptions;
use zeroize::Zeroizing;

use crate::secure::SecureError;

// Why: the Security framework reports `OSStatus` codes (SecBase.h) that the
// safe bindings do not name.
const ITEM_NOT_FOUND: i32 = -25300;
const DUPLICATE_ITEM: i32 = -25299;
const NOT_AVAILABLE: i32 = -25291;
const INTERACTION_NOT_ALLOWED: i32 = -25308;

pub(super) enum Insertion {
    Added,
    AlreadyPresent,
}

pub(super) fn read(service: &str, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
    match generic_password(PasswordOptions::new_generic_password(service, account)) {
        Ok(secret) => Ok(Some(Zeroizing::new(secret))),
        Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn set(service: &str, account: &str, secret: &[u8]) -> Result<(), Error> {
    set_generic_password(service, account, secret)
}

pub(super) fn add(service: &str, account: &str, secret: &[u8]) -> Result<Insertion, Error> {
    let mut options = ItemAddOptions::new(ItemAddValue::Data {
        class: ItemClass::generic_password(),
        data: CFData::from_buffer(secret),
    });
    options
        .set_service(service)
        .set_account_name(account)
        .set_label(service);
    match options.add() {
        Ok(()) => Ok(Insertion::Added),
        Err(error) if error.code() == DUPLICATE_ITEM => Ok(Insertion::AlreadyPresent),
        Err(error) => Err(error),
    }
}

pub(super) fn remove(service: &str, account: &str) -> Result<(), Error> {
    match delete_generic_password(service, account) {
        Ok(()) => Ok(()),
        Err(error) if error.code() == ITEM_NOT_FOUND => Ok(()),
        Err(error) => Err(error),
    }
}

pub(super) fn unavailable(error: Error) -> SecureError {
    SecureError::Unavailable {
        source: io::Error::other(error),
    }
}

// Why: a locked device keeps the item and the ciphertext; the keychain is
// unavailable now, not broken.
pub(super) fn keystore(error: Error) -> SecureError {
    if matches!(error.code(), NOT_AVAILABLE | INTERACTION_NOT_ALLOWED) {
        unavailable(error)
    } else {
        SecureError::Keystore {
            source: io::Error::other(error),
        }
    }
}
