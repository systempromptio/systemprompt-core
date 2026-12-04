//! The identity of a host product the device composition serves.
//!
//! A [`HostId`] names one host (`claude-code`, `opencode`, a host a
//! composition declares), a [`HostProductId`] the product family it belongs
//! to. Both are 1 to 48 characters of `a-z`, `0-9` and `-`, starting with
//! a letter; the bytes are the kebab ids the wire already carries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::IdValidationError;

pub(crate) const SLUG_MAX: usize = 48;

pub(crate) fn validate_slug(
    id_type: &'static str,
    value: &str,
    punctuation: &[u8],
) -> Result<(), IdValidationError> {
    let bytes = value.as_bytes();
    let Some(first) = bytes.first() else {
        return Err(IdValidationError::empty(id_type));
    };
    if bytes.len() > SLUG_MAX {
        return Err(IdValidationError::invalid(
            id_type,
            format!("longer than {SLUG_MAX} characters"),
        ));
    }
    if !first.is_ascii_lowercase() {
        return Err(IdValidationError::invalid(
            id_type,
            "must start with a lowercase letter",
        ));
    }
    let allowed = |byte: &u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || punctuation.contains(byte)
    };
    if bytes.iter().all(allowed) {
        Ok(())
    } else {
        Err(IdValidationError::invalid(
            id_type,
            "contains a character outside the id alphabet",
        ))
    }
}

crate::define_id!(HostId, checked, |value| {
    validate_slug("HostId", value, b"-")
});

crate::define_id!(HostProductId, checked, |value| {
    validate_slug("HostProductId", value, b"-")
});
