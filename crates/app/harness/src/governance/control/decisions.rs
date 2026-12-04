//! The governor's recent decisions, kept in memory and bounded, for the
//! session's governance detail to read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::VecDeque;

use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use serde_json::Value;
use systemprompt_engine::run::{ToolCall, Verdict};
use systemprompt_identifiers::engine::SessionId;
use systemprompt_models::session::governance::{DecisionRecord, Ruling};

pub(crate) const KEPT_DECISIONS: usize = 256;

// Why: the subject a rule is read against is the one field of the input
// that names what the tool acts on; tools name it differently.
const SUBJECT_KEYS: [&str; 6] = ["command", "file_path", "path", "url", "pattern", "query"];

// JSON: a tool call's input is the tool's own arguments object.
fn subject(input: &Value) -> String {
    SUBJECT_KEYS
        .iter()
        .find_map(|key| input.get(key).and_then(Value::as_str))
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn record(call: &ToolCall, verdict: &Verdict, at: DateTime<Utc>) -> DecisionRecord {
    DecisionRecord {
        session: call.session_id.clone(),
        call: call.call_id.clone(),
        tool: call.tool.clone(),
        subject: subject(&call.input),
        ruling: match verdict {
            Verdict::Allow => Ruling::Allow,
            Verdict::Deny { reason } => Ruling::Deny {
                reason: reason.clone(),
            },
        },
        at,
    }
}

#[derive(Debug, Default)]
pub(crate) struct DecisionLog(Mutex<VecDeque<DecisionRecord>>);

impl DecisionLog {
    pub(crate) fn push(&self, record: DecisionRecord) {
        let mut log = self.0.lock();
        if log.len() >= KEPT_DECISIONS {
            let _oldest = log.pop_front();
        }
        log.push_back(record);
    }

    pub(crate) fn for_session(&self, session: &SessionId) -> Vec<DecisionRecord> {
        self.0
            .lock()
            .iter()
            .filter(|record| &record.session == session)
            .cloned()
            .collect()
    }

    pub(crate) fn reset(&self) {
        self.0.lock().clear();
    }
}
