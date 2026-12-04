//! The device slot trait and the entry a member's builder becomes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::fmt::Display;

use systemprompt_identifiers::engine::ExtensionId;

use super::error::DeviceSlotError;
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
