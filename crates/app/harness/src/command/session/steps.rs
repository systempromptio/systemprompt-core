//! How the session projection writes a model step's end: the text messages
//! it ended, then one `step_finished` event naming them with the step's
//! finish reason, usage and the model of the message it belongs to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::session::{FinishReason, Part, Usage};
use systemprompt_models::sessions::{
    RemoteRoleLine, SessionCustomEvent, StepFinishedPayload, StepUsage,
};

use super::{SessionProjection, custom, message_id};

const fn step_usage(usage: &Usage) -> StepUsage {
    StepUsage {
        input: usage.input,
        output: usage.output,
        reasoning: usage.reasoning,
        cache_read: usage.cache_read,
        cache_write: usage.cache_write,
        cost_microdollars: usage.cost_microdollars,
    }
}

impl SessionProjection {
    pub(super) fn finish(
        &mut self,
        part: &Part,
        reason: FinishReason,
        usage: &Usage,
    ) -> Vec<RemoteRoleLine> {
        let ended = self.end_open();
        let mut lines = Self::ended(&ended);
        if !self.finished.insert(part.id.clone()) {
            return lines;
        }
        lines.extend(custom(&SessionCustomEvent::StepFinished(
            StepFinishedPayload {
                part_id: part.id.clone(),
                message_id: part.message_id.clone(),
                text_message_ids: ended.iter().map(message_id).collect(),
                reason: reason.as_str().to_owned(),
                usage: step_usage(usage),
                model: self.models.get(&part.message_id).cloned(),
            },
        )));
        lines
    }
}
