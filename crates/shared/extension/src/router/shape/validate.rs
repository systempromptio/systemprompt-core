//! The checks a route path and an extension's base path pass: the path
//! grammar, the reserved prefixes and the `/api/` space an extension mounts
//! under.
//!
//! A base is checked here against the kernel's reserved paths; the
//! composition and the API mount check it against the whole table.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::super::overlap::{reserved_below, reserved_holding};
use crate::contribute::ContributionError;
use crate::reserved::Reservations;

#[must_use]
pub fn reserved_prefix_of(reservations: Reservations, path: &str) -> Option<&'static str> {
    reserved_holding(reservations, path).map(|entry| entry.path)
}

pub(super) fn route_path_is_valid(path: &str, allow_params: bool) -> bool {
    if path == "/" {
        return true;
    }
    path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains("//")
        && !path.contains("..")
        && path.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'-' | b'_' | b'/' | b'.')
                || (allow_params && matches!(b, b'{' | b'}' | b'*'))
        })
}

pub(super) fn trailing_slash_literal(path: &str) -> bool {
    path.strip_suffix('/')
        .is_some_and(|head| head.len() > 1 && route_path_is_valid(head, false))
}

pub(super) fn validate_extension_base(path: &'static str) -> Result<(), ContributionError> {
    if !path.starts_with("/api/")
        || !route_path_is_valid(path, false)
        || path.contains('.')
        || reserved_below(Reservations::default(), path).is_some()
    {
        return Err(ContributionError::InvalidBase(path));
    }
    Ok(())
}
