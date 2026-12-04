//! The device slot trait and the entry a member's builder becomes.
//!
//! A builder's value is built when the member contributes it, or deferred to
//! assembly, where it is built from the values provided by then.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::fmt::Display;

use systemprompt_identifiers::engine::ExtensionId;

use super::error::{DeviceSlotError, ProvideError};
use super::resolved::DeviceResolved;

/// A contribution point owned by a capability of the device composition.
///
/// A member fills `Builder` through `DeviceContributions::slot`; every
/// builder method only stores. `build` runs once at assembly over every
/// admitted member's entry, in `ORDER`, and its result is shared as
/// `Arc<Self::Built>`.
pub trait DeviceSlot: 'static {
    type Builder: Default + Send + 'static;
    type Built: Send + Sync + 'static;
    const ORDER: SlotOrder;
    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError>;
}

/// The order a slot's entries reach `build`: core members first, or the
/// composition's order. A `CoreFirst` slot no core member contributes to is
/// not built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotOrder {
    CoreFirst,
    Composition,
}

/// One member's builder for one slot.
#[derive(Debug)]
pub struct DeviceSlotEntry<B> {
    pub owner: ExtensionId,
    pub builder: B,
}

type Later<T> = Box<dyn FnOnce(&DeviceResolved<'_>) -> Result<T, ProvideError> + Send>;

pub(super) enum Deferred<T> {
    Ready(T),
    Later(Later<T>),
}

impl<T> Deferred<T> {
    pub(super) fn later<F>(build: F) -> Self
    where
        F: FnOnce(&DeviceResolved<'_>) -> Result<T, ProvideError> + Send + 'static,
    {
        Self::Later(Box::new(build))
    }

    pub(super) fn resolve(self, r: &DeviceResolved<'_>) -> Result<T, ProvideError> {
        match self {
            Self::Ready(value) => Ok(value),
            Self::Later(build) => build(r),
        }
    }
}

pub(super) fn resolved<T>(
    owner: &ExtensionId,
    items: Vec<Deferred<T>>,
    r: &DeviceResolved<'_>,
) -> Result<Vec<T>, DeviceSlotError> {
    items
        .into_iter()
        .map(|item| {
            item.resolve(r).map_err(|source| DeviceSlotError::Provide {
                owner: owner.clone(),
                source,
            })
        })
        .collect()
}

pub(super) fn keyed<K, V>(
    slot: &'static str,
    items: impl IntoIterator<Item = (ExtensionId, K, V)>,
) -> Result<BTreeMap<K, (ExtensionId, V)>, DeviceSlotError>
where
    K: Ord + Display,
{
    let mut map: BTreeMap<K, (ExtensionId, V)> = BTreeMap::new();
    for (owner, key, value) in items {
        if let Some((first, _)) = map.get(&key) {
            return Err(DeviceSlotError::Duplicate {
                slot,
                key: key.to_string(),
                first: first.clone(),
                second: owner,
            });
        }
        map.insert(key, (owner, value));
    }
    Ok(map)
}
