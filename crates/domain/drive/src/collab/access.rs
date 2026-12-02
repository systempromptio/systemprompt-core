//! Typed reads of the Loro values and children the live models hold.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::{Container, LoroMap, LoroMovableList, LoroText, LoroValue, ValueOrContainer};
use systemprompt_identifiers::DocumentNodeId;

pub(super) fn map_at(list: &LoroMovableList, at: usize) -> Option<LoroMap> {
    match list.get(at)? {
        ValueOrContainer::Container(Container::Map(map)) => Some(map),
        _ => None,
    }
}

pub(super) fn string_of(map: &LoroMap, key: &str) -> Option<String> {
    match map.get(key)? {
        ValueOrContainer::Value(LoroValue::String(value)) => Some(value.to_string()),
        _ => None,
    }
}

pub(super) fn int_of(map: &LoroMap, key: &str) -> Option<i64> {
    match map.get(key)? {
        ValueOrContainer::Value(LoroValue::I64(value)) => Some(value),
        ValueOrContainer::Value(LoroValue::Double(value)) if value.is_finite() => {
            Some(value.round() as i64)
        },
        ValueOrContainer::Value(LoroValue::String(value)) => value.trim().parse().ok(),
        _ => None,
    }
}

pub(super) fn id_of(map: &LoroMap) -> Option<DocumentNodeId> {
    string_of(map, "id").and_then(|id| DocumentNodeId::try_new(id).ok())
}

pub(super) fn list_of(map: &LoroMap, key: &str) -> Option<LoroMovableList> {
    match map.get(key)? {
        ValueOrContainer::Container(Container::MovableList(list)) => Some(list),
        _ => None,
    }
}

pub(super) fn map_of(map: &LoroMap, key: &str) -> Option<LoroMap> {
    match map.get(key)? {
        ValueOrContainer::Container(Container::Map(child)) => Some(child),
        _ => None,
    }
}

pub(super) fn text_of(map: &LoroMap) -> Option<LoroText> {
    match map.get("text")? {
        ValueOrContainer::Container(Container::Text(text)) => Some(text),
        _ => None,
    }
}

pub(super) fn child_map(parent: &LoroMap, key: &str) -> loro::LoroResult<LoroMap> {
    map_of(parent, key).map_or_else(|| parent.ensure_mergeable_map(key), Ok)
}

pub(super) fn child_list(parent: &LoroMap, key: &str) -> loro::LoroResult<LoroMovableList> {
    list_of(parent, key).map_or_else(|| parent.ensure_mergeable_movable_list(key), Ok)
}

pub(super) fn position(list: &LoroMovableList, id: &DocumentNodeId) -> Option<usize> {
    (0..list.len()).find(|at| map_at(list, *at).and_then(|map| id_of(&map)).as_ref() == Some(id))
}
