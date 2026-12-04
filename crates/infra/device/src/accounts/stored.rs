//! The lenient reading of ids the account store keeps.
//!
//! A stored instance key or install id that is empty, not a string, or
//! otherwise refused by its identifier type reads as absent, so loading
//! repairs it (a fresh instance key, the running install id) instead of
//! refusing the whole file. Only the reader is lenient: every id the store
//! holds in memory is the strict identifier type.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};
use systemprompt_identifiers::{InstallId, InstanceKey};

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredText {
    Text(String),
    Other(IgnoredAny),
}

impl StoredText {
    fn into_text(self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text),
            Self::Other(_) => None,
        }
    }
}

fn read_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<StoredText>::deserialize(deserializer)?.and_then(StoredText::into_text))
}

pub(crate) fn instance_key<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<InstanceKey>, D::Error> {
    Ok(read_text(deserializer)?.and_then(|text| InstanceKey::try_new(text).ok()))
}

pub(crate) fn install_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<InstallId>, D::Error> {
    Ok(read_text(deserializer)?.and_then(|text| InstallId::try_new(text).ok()))
}
