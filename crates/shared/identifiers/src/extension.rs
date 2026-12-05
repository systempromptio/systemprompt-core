//! Extension identifier: the id an extension registers under.
//!
//! One id is shared by an extension's engine, instance and shell halves and
//! keyed in `extension_migrations.extension_id`, the profile's
//! disabled-extension list, the `infra db` `--extension` arguments and a
//! manifest's `host_extensions`.
//!
//! `try_new`, `FromStr` and `Deserialize` refuse a blank value (a registry id,
//! which may carry underscores); `new` takes a value already known to be
//! valid. A device or bridge edge id is a slug: 1 to 64 characters of `a-z`,
//! `0-9` and single hyphens, starting with a letter and not ending with a
//! hyphen, checked by `try_new_slug` and the [`slug`] serde helpers. An
//! extension names its own id with [`extension_id!`](crate::extension_id),
//! which checks the slug rule while compiling and yields a `const` id.
//!
//! The sqlx binding is TEXT, and `TEXT[]` for a slice or `Vec`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::borrow::{Borrow, Cow};
use std::fmt;
use std::str::FromStr;

use crate::error::IdValidationError;
use crate::{DbValue, ToDbValue};

const KIND: &str = "ExtensionId";

/// The id of an extension.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct ExtensionId(Cow<'static, str>);

impl ExtensionId {
    pub const MAX_SLUG_LEN: usize = 64;

    pub fn new(id: impl Into<String>) -> Self {
        Self(Cow::Owned(id.into()))
    }

    pub fn try_new(value: impl Into<String>) -> Result<Self, IdValidationError> {
        let value = value.into();
        crate::macros::validate_non_empty(KIND, &value)?;
        Ok(Self(Cow::Owned(value)))
    }

    #[doc(hidden)]
    pub const fn from_checked_literal(value: &'static str) -> Self {
        Self(Cow::Borrowed(value))
    }

    pub fn try_new_slug(value: impl Into<String>) -> Result<Self, IdValidationError> {
        let value = value.into();
        if !Self::is_slug(&value) {
            return Err(IdValidationError::invalid(
                KIND,
                "expected 1 to 64 kebab-case characters starting with a letter",
            ));
        }
        Ok(Self(Cow::Owned(value)))
    }

    pub const fn is_slug(value: &str) -> bool {
        let bytes = value.as_bytes();
        if bytes.is_empty() || bytes.len() > Self::MAX_SLUG_LEN || !bytes[0].is_ascii_lowercase() {
            return false;
        }
        let mut previous = bytes[0];
        let mut index = 1;
        while index < bytes.len() {
            let byte = bytes[index];
            let allowed = byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || (byte == b'-' && previous != b'-');
            if !allowed {
                return false;
            }
            previous = byte;
            index += 1;
        }
        previous != b'-'
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ExtensionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ExtensionId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for ExtensionId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl PartialEq<&str> for ExtensionId {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<str> for ExtensionId {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<ExtensionId> for &str {
    fn eq(&self, other: &ExtensionId) -> bool {
        *self == other.as_str()
    }
}

impl PartialEq<ExtensionId> for str {
    fn eq(&self, other: &ExtensionId) -> bool {
        self == other.as_str()
    }
}

impl From<ExtensionId> for String {
    fn from(id: ExtensionId) -> Self {
        id.0.into_owned()
    }
}

impl From<&ExtensionId> for String {
    fn from(id: &ExtensionId) -> Self {
        id.as_str().to_owned()
    }
}

impl ToDbValue for ExtensionId {
    fn to_db_value(&self) -> DbValue {
        DbValue::String(self.as_str().to_owned())
    }
}

impl ToDbValue for &ExtensionId {
    fn to_db_value(&self) -> DbValue {
        DbValue::String(self.as_str().to_owned())
    }
}

impl TryFrom<String> for ExtensionId {
    type Error = IdValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for ExtensionId {
    type Error = IdValidationError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl FromStr for ExtensionId {
    type Err = IdValidationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl<'de> serde::Deserialize<'de> for ExtensionId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::try_new(value).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "sqlx")]
impl sqlx::Type<sqlx::Postgres> for ExtensionId {
    fn type_info() -> <sqlx::Postgres as sqlx::Database>::TypeInfo {
        <String as sqlx::Type<sqlx::Postgres>>::type_info()
    }

    fn compatible(ty: &<sqlx::Postgres as sqlx::Database>::TypeInfo) -> bool {
        <String as sqlx::Type<sqlx::Postgres>>::compatible(ty)
    }
}

#[cfg(feature = "sqlx")]
impl sqlx::postgres::PgHasArrayType for ExtensionId {
    fn array_type_info() -> sqlx::postgres::PgTypeInfo {
        <String as sqlx::postgres::PgHasArrayType>::array_type_info()
    }

    fn array_compatible(ty: &sqlx::postgres::PgTypeInfo) -> bool {
        <String as sqlx::postgres::PgHasArrayType>::array_compatible(ty)
    }
}

#[cfg(feature = "sqlx")]
impl<'q> sqlx::Encode<'q, sqlx::Postgres> for ExtensionId {
    fn encode_by_ref(
        &self,
        buf: &mut <sqlx::Postgres as sqlx::Database>::ArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <&str as sqlx::Encode<'q, sqlx::Postgres>>::encode(self.as_str(), buf)
    }
}

#[cfg(feature = "sqlx")]
impl<'r> sqlx::Decode<'r, sqlx::Postgres> for ExtensionId {
    fn decode(
        value: <sqlx::Postgres as sqlx::Database>::ValueRef<'r>,
    ) -> Result<Self, sqlx::error::BoxDynError> {
        let raw = <String as sqlx::Decode<'r, sqlx::Postgres>>::decode(value)?;
        Ok(Self(Cow::Owned(raw)))
    }
}

/// Serde helpers that read extension ids under the slug rule.
pub mod slug {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer};

    use super::ExtensionId;

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ExtensionId, D::Error> {
        let value = String::deserialize(d)?;
        ExtensionId::try_new_slug(value).map_err(serde::de::Error::custom)
    }

    pub fn deserialize_vec<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ExtensionId>, D::Error> {
        Vec::<String>::deserialize(d)?
            .into_iter()
            .map(|value| ExtensionId::try_new_slug(value).map_err(serde::de::Error::custom))
            .collect()
    }

    pub fn deserialize_map<'de, K, D>(d: D) -> Result<BTreeMap<K, Vec<ExtensionId>>, D::Error>
    where
        K: Deserialize<'de> + Ord,
        D: Deserializer<'de>,
    {
        BTreeMap::<K, Vec<String>>::deserialize(d)?
            .into_iter()
            .map(|(key, values)| {
                values
                    .into_iter()
                    .map(|value| ExtensionId::try_new_slug(value).map_err(serde::de::Error::custom))
                    .collect::<Result<Vec<_>, _>>()
                    .map(|ids| (key, ids))
            })
            .collect()
    }
}

#[macro_export]
macro_rules! extension_id {
    ($value:literal) => {{
        const ID: $crate::ExtensionId = {
            ::core::assert!(
                $crate::ExtensionId::is_slug($value),
                "not a well-formed extension id"
            );
            $crate::ExtensionId::from_checked_literal($value)
        };
        ID
    }};
}
