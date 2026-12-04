//! The device's own identities: an account entry, the instance key that
//! namespaces managed content as `<key>-<id>`, the installation id that feeds
//! the device fingerprint, and the phone feature a member policy names.
//!
//! The account, instance and install ids are non-empty and otherwise kept
//! verbatim. A [`PhoneFeatureId`] is the snake-case key of an instance's
//! phone member policy (`chat`, `runs`, `approvals`, …): 1 to 48
//! characters of `a-z`, `0-9` and `_`, starting with a letter.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::host::validate_slug;

crate::define_id!(AccountId, checked, |value| {
    crate::macros::validate_non_empty("AccountId", value)
});

crate::define_id!(InstanceKey, checked, |value| {
    crate::macros::validate_non_empty("InstanceKey", value)
});

crate::define_id!(InstallId, checked, |value| {
    crate::macros::validate_non_empty("InstallId", value)
});

crate::define_id!(PhoneFeatureId, checked, |value| {
    validate_slug("PhoneFeatureId", value, b"_")
});
