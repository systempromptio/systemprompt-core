//! Reading a field that may be absent, null or a value, keeping all three
//! apart.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Deserializer};

/// A field that may be absent (`None`), null (`Some(None)`) or set.
pub type Nullable<T> = Option<Option<T>>;

pub(crate) fn present<'de, D, T>(deserializer: D) -> Result<Nullable<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
