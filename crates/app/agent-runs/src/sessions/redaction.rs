//! [`AuditRedaction`]: the server's redaction of tool-call arguments, by the
//! audit views' rules (`systemprompt_logging::sanitize`).
//!
//! A value under a secret-named key is replaced whole; every other string is
//! scrubbed of embedded credentials (URL userinfo, secret query parameters).
//! Argument text is redacted only when it is a whole JSON object or array: a
//! streamed fragment of arguments cannot be judged by its field names, so it
//! is withheld and replaced by the placeholder. The complete, redacted
//! arguments reach a client in the transcript once the call has ended.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::{Map, Value};
use systemprompt_logging::sanitize::{
    REDACTION_PLACEHOLDER, is_redacted, sanitize_message, scrub_value,
};
use systemprompt_models::sessions::ArgumentRedaction;

/// The key under which an AG-UI message carries a tool call's argument text.
const ARGUMENTS_KEY: &str = "arguments";

#[derive(Debug, Clone, Copy, Default)]
pub struct AuditRedaction;

impl AuditRedaction {
    /// The redacted, length-capped summary of a held call's input, as an
    /// approval shows it.
    // JSON: the held call's arguments are the tool's own JSON object.
    #[must_use]
    pub fn summary(&self, arguments: &Value) -> String {
        sanitize_message(&self.redact_value(None, arguments).to_string())
    }

    // JSON: a free-form AG-UI value, walked to redact by field name.
    fn redact_value(&self, key: Option<&str>, value: &Value) -> Value {
        if key.is_some_and(is_redacted) {
            return Value::String(REDACTION_PLACEHOLDER.to_owned());
        }
        match value {
            Value::String(text) if key == Some(ARGUMENTS_KEY) => {
                Value::String(self.redact_arguments(text))
            },
            Value::String(text) => Value::String(scrub_value(text)),
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| self.redact_value(None, item))
                    .collect(),
            ),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(name, item)| (name.clone(), self.redact_value(Some(name), item)))
                    .collect::<Map<String, Value>>(),
            ),
            other => other.clone(),
        }
    }
}

impl ArgumentRedaction for AuditRedaction {
    fn redact_arguments(&self, raw: &str) -> String {
        match serde_json::from_str::<Value>(raw) {
            Ok(value @ (Value::Object(_) | Value::Array(_))) => {
                self.redact_value(None, &value).to_string()
            },
            _ => REDACTION_PLACEHOLDER.to_owned(),
        }
    }

    // JSON: AG-UI message snapshots are free-form.
    fn redact_message(&self, raw: &Value) -> Value {
        self.redact_value(None, raw)
    }
}
