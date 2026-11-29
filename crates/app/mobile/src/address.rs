//! [`InstanceAddress`], the address a person types or scans for an instance,
//! and the [`CleartextPolicy`] that decides whether plain HTTP may reach it.
//!
//! Android's network security configuration does not reach the library's
//! own sockets, so this is the only place cleartext is decided. The policy
//! is the app's explicit statement: empty, as a release build passes it,
//! every `http://` address is refused with `MobileError::CleartextRefused`
//! before any connection is made.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use url::Url;

use crate::error::MobileError;

/// The hosts this app lets the library reach over plain HTTP. Only a debug
/// build lists any (the emulator's `10.0.2.2`, `localhost`, a development
/// machine); a release build passes none.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct CleartextPolicy {
    pub allowed_hosts: Vec<String>,
}

impl CleartextPolicy {
    fn admits(&self, host: &str) -> bool {
        let host = host.trim_start_matches('[').trim_end_matches(']');
        self.allowed_hosts.iter().any(|allowed| {
            allowed
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .eq_ignore_ascii_case(host)
        })
    }

    pub(crate) fn check(&self, address: &str) -> Result<(), MobileError> {
        match Url::parse(address.trim()) {
            Ok(url) if url.scheme() == "http" => {
                if url.host_str().is_some_and(|host| self.admits(host)) {
                    Ok(())
                } else {
                    Err(MobileError::CleartextRefused)
                }
            },
            Ok(_) | Err(_) => Ok(()),
        }
    }
}

/// The origin of an instance: HTTPS, or plain HTTP to a host the app's
/// [`CleartextPolicy`] lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceAddress(String);

impl InstanceAddress {
    pub fn parse(input: &str, cleartext: &CleartextPolicy) -> Result<Self, MobileError> {
        let Ok(url) = Url::parse(input.trim()) else {
            return Err(MobileError::InvalidAddress);
        };
        let names_only_an_origin = url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && matches!(url.path(), "" | "/");
        let admitted = match (url.scheme(), url.host_str()) {
            ("https", Some(_)) => true,
            ("http", Some(_)) => {
                cleartext.check(input)?;
                true
            },
            _ => false,
        };
        if !(names_only_an_origin && admitted) {
            return Err(MobileError::InvalidAddress);
        }
        Ok(Self(url.origin().ascii_serialization()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn join(&self, path: &str) -> String {
        format!("{}{path}", self.0)
    }
}
