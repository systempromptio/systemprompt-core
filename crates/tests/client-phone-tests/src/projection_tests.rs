//! The phone's projection of a session event: every free-form AG-UI field
//! (tool results, state snapshots and deltas, custom values) is redacted the
//! way tool-call arguments are, so no raw value reaches the phone.

use serde_json::{Value, json};
use systemprompt_models::sessions::{ArgumentRedaction, ClientSessionEvent, SessionEvent};

struct Marker;

impl ArgumentRedaction for Marker {
    fn redact_arguments(&self, _raw: &str) -> String {
        "[REDACTED]".to_owned()
    }

    fn redact_message(&self, _raw: &Value) -> Value {
        json!({"redacted": true})
    }
}
#[test]
fn the_client_stream_never_carries_raw_results_state_or_custom_values() {
    for event in [
        json!({"type": "TOOL_CALL_RESULT", "timestamp": "2026-11-28T10:00:00Z", "messageId": "m1", "toolCallId": "t1", "content": {"out": "s3cr3t"}, "role": "tool"}),
        json!({"type": "STATE_SNAPSHOT", "timestamp": "2026-11-28T10:00:00Z", "snapshot": {"key": "s3cr3t"}}),
        json!({"type": "STATE_DELTA", "timestamp": "2026-11-28T10:00:00Z", "delta": [{"op": "add", "path": "/key", "value": "s3cr3t"}]}),
        json!({"type": "CUSTOM", "timestamp": "2026-11-28T10:00:00Z", "name": "anything", "value": {"key": "s3cr3t"}}),
    ] {
        let raw: SessionEvent =
            serde_json::from_value(json!({"seq": 5, "turn": 0, "event": event})).expect("decodes");
        let client =
            serde_json::to_value(ClientSessionEvent::project(raw, &Marker)).expect("encodes");
        assert!(
            !client.to_string().contains("s3cr3t"),
            "served verbatim: {client}"
        );
    }
}
