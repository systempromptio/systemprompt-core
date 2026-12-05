//! Extension identifier: the id an extension registers under.
//!
//! One id is shared by an extension's engine, instance and shell halves and
//! keyed in `extension_migrations.extension_id`, the profile's
//! disabled-extension list, the `infra db` `--extension` arguments and a
//! manifest's `host_extensions`.
//!
//! `try_new`, `FromStr` and `Deserialize` refuse a blank value; `new` takes a
//! value already known to be valid. An extension names its own id with
//! [`extension_id!`](crate::extension_id), which checks the literal while
//! compiling and yields a `const` id with no allocation.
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

#[macro_export]
macro_rules! extension_id {
    ($value:literal) => {{
        const ID: $crate::ExtensionId = {
            ::core::assert!(
                !$value.trim_ascii().is_empty(),
                "an extension id is not blank"
            );
            $crate::ExtensionId::from_checked_literal($value)
        };
        ID
    }};
}
