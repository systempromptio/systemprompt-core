//! A change applied to a proposal, and the field-by-field difference a card
//! shows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
// JSON: the proposal is compared field by field through its own encoding, so
// a field added to it is compared without a second list to keep in step.
use serde_json::{Map, Value};

use crate::model::{ChatChanges, ChatProposal};

const TRIGGERS: [&str; 3] = ["repeat", "once", "event"];
const CLEARED_BY_EMPTY: [&str; 4] = ["once", "check", "repository", "repositoryCredential"];

/// A field of a scheduled task, as the card names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProposalField {
    Name,
    Instructions,
    Repeat,
    Time,
    Days,
    Day,
    Cron,
    Timezone,
    Once,
    Event,
    Command,
    Check,
    Retry,
    Permissions,
    Folder,
    Connectors,
    Repository,
    Branch,
    RepositoryCredential,
    CloudConnectors,
    Secrets,
    Notify,
    Where,
}

/// One field that changes: what it was and what it becomes, as plain values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: ProposalField,
    pub before: Option<String>,
    pub after: Option<String>,
}

pub fn apply(
    before: &ChatProposal,
    changes: &ChatChanges,
) -> Result<ChatProposal, serde_json::Error> {
    let mut next = encoded(before);
    let given = encoded(changes);
    if TRIGGERS
        .iter()
        .any(|key| given.get(*key).is_some_and(|value| !value.is_null()))
    {
        next.remove("once");
        next.remove("event");
        next.insert("repeat".to_owned(), Value::from("manual"));
    }
    for (key, value) in given {
        if value.is_null() {
            next.remove(&key);
        } else {
            next.insert(key, value);
        }
    }
    for key in CLEARED_BY_EMPTY {
        if next.get(key).and_then(Value::as_str) == Some("") {
            next.remove(key);
            if key == "repository" {
                next.remove("branch");
                next.remove("repositoryCredential");
            }
        }
    }
    serde_json::from_value(Value::Object(next))
}

pub fn diff(
    before: &ChatProposal,
    changes: &ChatChanges,
) -> Result<Vec<FieldChange>, serde_json::Error> {
    Ok(compare(before, &apply(before, changes)?))
}

pub fn compare(before: &ChatProposal, after: &ChatProposal) -> Vec<FieldChange> {
    let (old, new) = (encoded(before), encoded(after));
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|key| old.get(*key) != new.get(*key))
        .filter_map(|key| {
            let field = serde_json::from_value(Value::String(key.clone())).ok()?;
            Some(FieldChange {
                field,
                before: old.get(key).map(render),
                after: new.get(key).map(render),
            })
        })
        .collect()
}

// JSON: a proposal's own encoding, compared field by field.
fn encoded<T: Serialize>(value: &T) -> Map<String, Value> {
    match serde_json::to_value(value) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

// JSON: one field's encoded value, shown as plain text.
fn render(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(render).collect::<Vec<_>>().join(", "),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, inner)| format!("{key}: {}", render(inner)))
            .collect::<Vec<_>>()
            .join("; "),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
