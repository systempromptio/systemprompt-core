//! Marking a tool call that never ran, or was cut short, on its stored part,
//! with the keys of `systemprompt_models::session::run::denied`, so a reader
//! need not parse the error text.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;
use systemprompt_models::session::JsonMap;
use systemprompt_models::session::run::denied::KEY;

pub(crate) fn marker(kind: &str, detail: Option<(&str, &str)>) -> JsonMap {
    let mut metadata = JsonMap::new();
    metadata.insert(KEY.to_owned(), Value::String(kind.to_owned()));
    if let Some((key, text)) = detail {
        metadata.insert(key.to_owned(), Value::String(text.to_owned()));
    }
    metadata
}
