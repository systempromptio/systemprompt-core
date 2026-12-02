//! Reading a field that may be absent, null or a value, keeping all three apart.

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
