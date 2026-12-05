//! How a desktop line ends: it authenticates and goes live, or fails and hands
//! back what it queued.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::RemoteError;

use super::router::{DesktopRouter, LineId, Switched};

impl DesktopRouter {
    // Why: authenticated, this line replaces the live one, and older handshakes are
    // moot (the host cancels them).
    pub fn authenticated(&mut self, line: LineId) -> Switched {
        let Some(phone) = self.line_phone(line) else {
            return Switched::default();
        };
        let mut switched = Switched::default();
        if let Some(lines) = self.phones_mut(phone) {
            if let Some(index) = lines
                .pending
                .iter()
                .position(|candidate| *candidate == line)
            {
                switched.moot = lines
                    .pending
                    .drain(..=index)
                    .filter(|candidate| *candidate != line)
                    .collect();
            }
            switched.replaced = lines.live.replace(line);
        }
        self.finish_handshakes(1 + switched.moot.len());
        for moot in &switched.moot {
            self.drop_line(*moot);
        }
        self.settle(line);
        if let Some(replaced) = switched.replaced {
            self.fail_line(replaced, RemoteError::closed("replaced"));
        }
        switched
    }

    // Why: not authenticated (refused or timed out); what queued up meanwhile
    // belongs to the channel below.
    pub fn handshake_failed(&mut self, line: LineId) -> Vec<LineId> {
        let mut woken = Vec::new();
        let queued = self.drain_queue(line);
        for envelope in queued {
            self.forward_below(line, envelope, &mut woken);
        }
        if let Some(phone) = self.line_phone(line)
            && let Some(lines) = self.phones_mut(phone)
            && let Some(index) = lines
                .pending
                .iter()
                .position(|candidate| *candidate == line)
        {
            lines.pending.remove(index);
            self.finish_handshakes(1);
        }
        self.drop_line(line);
        woken
    }

    // Why: a line's reader is over; the host forgets it once its peer has detached.
    pub fn remove(&mut self, line: LineId) {
        if let Some(phone) = self.line_phone(line)
            && let Some(lines) = self.phones_mut(phone)
            && lines.live == Some(line)
        {
            lines.live = None;
        }
        self.drop_line(line);
    }

    // Why: the relay link failed; every line's reader fails with it.
    pub fn link_failed(&mut self, error: &RemoteError) -> Vec<LineId> {
        let lines = self.line_ids();
        for line in &lines {
            self.fail_line(*line, error.clone());
        }
        lines
    }
}
