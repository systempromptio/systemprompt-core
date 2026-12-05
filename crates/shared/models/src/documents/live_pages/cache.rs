//! A read's cache rules: the call identity and the runtime's freshness.
//!
//! The identity is the server, the tool and the input with its object keys
//! sorted, hashed, so inputs that differ only in key order are one call (an
//! approval binds to the same hash). Only a tool the operator lists
//! as a read is ever stored or served. Omitted options store a
//! read for five minutes and never serve it (`staleTime` 0); `{staleTime,
//! gcTime}` serves an entry younger than `staleTime` and keeps it for
//! `gcTime` (both at most 7 days); `refresh` runs the tool and overwrites
//! the entry; `false` neither serves nor stores. A served result carries
//! `cache: {storedAt, revalidating: false}`; any `cache` member a tool sent
//! itself is dropped before storing and before answering.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
// JSON: MCP-protocol boundary, a tool's input and result are schema-less.
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

const MAX_LIFETIME_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const DEFAULT_GC_MS: i64 = 5 * 60 * 1000;
const MAX_STORED_BYTES: usize = 1024 * 1024;
const MARKER: &str = "cache";

/// The `cache` option of a call: a switch or tuned lifetimes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CacheOption {
    Switch(bool),
    Tuned(CacheTuning),
}

/// The tuned lifetimes of a cached read, in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CacheTuning {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gc_time: Option<i64>,
    #[serde(default)]
    pub refresh: bool,
}

/// How long a read may be served and kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Freshness {
    pub serve_within_ms: i64,
    pub keep_ms: i64,
}

impl Freshness {
    #[must_use]
    pub fn of(option: Option<&CacheOption>) -> Self {
        let tuning = match option {
            Some(CacheOption::Switch(false)) => {
                return Self {
                    serve_within_ms: 0,
                    keep_ms: 0,
                };
            },
            None | Some(CacheOption::Switch(true)) => CacheTuning::default(),
            Some(CacheOption::Tuned(tuning)) => *tuning,
        };
        let keep_ms = tuning
            .gc_time
            .unwrap_or(DEFAULT_GC_MS)
            .clamp(0, MAX_LIFETIME_MS);
        let stale = tuning.stale_time.unwrap_or(0).clamp(0, keep_ms);
        Self {
            serve_within_ms: if tuning.refresh { 0 } else { stale },
            keep_ms,
        }
    }

    #[must_use]
    pub fn serves(self, stored_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
        self.serve_within_ms > 0 && now - stored_at < Duration::milliseconds(self.serve_within_ms)
    }

    #[must_use]
    pub fn expiry(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        (self.keep_ms > 0).then(|| now + Duration::milliseconds(self.keep_ms))
    }
}

// JSON: MCP-protocol boundary, the call's input as the page sent it.
#[must_use]
pub fn input_hash(input: &Value) -> String {
    let canonical = sorted(input).to_string();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes()))
}

// JSON: a tool's input schema as its server lists it.
#[must_use]
pub fn schema_digest(schema: &Value) -> String {
    input_hash(schema)
}

// JSON: rebuilds a schema-less value with sorted keys.
fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, inner)| (key.clone(), sorted(inner)))
                    .collect::<Map<_, _>>(),
            )
        },
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

// JSON: MCP-protocol boundary, a tool result.
#[must_use]
pub fn stripped(mut result: Value) -> Value {
    if let Some(object) = result.as_object_mut() {
        object.remove(MARKER);
    }
    result
}

// JSON: MCP-protocol boundary, a tool result.
#[must_use]
pub fn storable(result: &Value) -> bool {
    result.get("isError").and_then(Value::as_bool) != Some(true)
        && result.to_string().len() <= MAX_STORED_BYTES
}

// JSON: MCP-protocol boundary, a stored tool result served again.
#[must_use]
pub fn served(mut result: Value, stored_at: DateTime<Utc>) -> Value {
    if let Some(object) = result.as_object_mut() {
        object.insert(
            MARKER.to_owned(),
            json!({ "storedAt": stored_at.timestamp_millis(), "revalidating": false }),
        );
    }
    result
}
