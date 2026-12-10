//! Usage accounting and the closing events of a Messages stream.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;

use super::MessagesDecoder;
use crate::llm::event::{Event, FinishReason, Usage};

impl MessagesDecoder {
    // JSON: a Messages `usage` object, read field by field.
    pub(super) fn merge_usage(&mut self, usage: Option<&Value>) {
        let Some(usage) = usage else { return };
        let count = |key: &str| usage.get(key).and_then(Value::as_u64);
        self.input = count("input_tokens").or(self.input);
        self.output = count("output_tokens").or(self.output);
        self.cache_read = count("cache_read_input_tokens").or(self.cache_read);
        self.cache_write = count("cache_creation_input_tokens").or(self.cache_write);
    }

    pub(super) fn final_events(&mut self) -> Vec<Event> {
        self.complete = true;
        let mut events = Vec::with_capacity(2);
        if self.input.is_some() || self.output.is_some() {
            let cache_read = self.cache_read.unwrap_or(0);
            let cache_write = self.cache_write.unwrap_or(0);
            events.push(Event::Usage(Usage {
                input: self
                    .input
                    .unwrap_or(0)
                    .saturating_add(cache_read)
                    .saturating_add(cache_write),
                output: self.output.unwrap_or(0),
                reasoning: 0,
                cache_read,
                cache_write,
            }));
        }
        let reason = match self.stop_reason.as_deref() {
            Some("end_turn" | "stop_sequence" | "pause_turn") => FinishReason::Stop,
            Some("tool_use") => FinishReason::ToolCalls,
            Some("max_tokens" | "model_context_window_exceeded") => FinishReason::Length,
            Some("refusal") => FinishReason::ContentFilter,
            Some(other) => FinishReason::Other(other.to_owned()),
            None => FinishReason::Other("unknown".to_owned()),
        };
        events.push(Event::Finish { reason });
        events
    }
}
