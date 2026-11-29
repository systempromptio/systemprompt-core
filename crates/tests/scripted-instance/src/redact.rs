//! The scripted instance's argument redaction: what the client stream and
//! the session read apply through `ClientSessionEvent::project`.
//!
//! Every tool-call argument becomes [`ScriptedRedaction::REDACTED`], in a
//! `TOOL_CALL_ARGS` delta and under every `arguments` key of a message
//! snapshot, so a test can tell from the served text alone that no raw
//! argument left the instance. Tool results, state and custom values keep
//! their structure with every `arguments` key inside them redacted, as the
//! instance's audit redaction keeps theirs, so a client decodes a custom
//! event such as `approval_requested` from what was served.

use serde_json::Value;
use systemprompt_models::sessions::ArgumentRedaction;

const ARGUMENTS: &str = "arguments";

#[derive(Debug, Clone, Copy, Default)]
pub struct ScriptedRedaction;

impl ScriptedRedaction {
    pub const REDACTED: &'static str = "[redacted]";
}

impl ArgumentRedaction for ScriptedRedaction {
    fn redact_arguments(&self, _raw: &str) -> String {
        Self::REDACTED.to_owned()
    }

    fn redact_message(&self, raw: &Value) -> Value {
        redacted(raw)
    }

    fn redact_value(&self, raw: &Value) -> Value {
        redacted(raw)
    }
}

fn redacted(value: &Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, field)| {
                    let field = if key == ARGUMENTS {
                        Value::String(ScriptedRedaction::REDACTED.to_owned())
                    } else {
                        redacted(field)
                    };
                    (key.clone(), field)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(redacted).collect()),
        other => other.clone(),
    }
}
