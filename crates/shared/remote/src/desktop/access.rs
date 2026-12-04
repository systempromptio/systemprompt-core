//! A desktop line's sealing, rejection and settle state, and the router's
//! internal bookkeeping.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_remote_wire::ids::PeerId;

use crate::envelope::Envelope;
use crate::error::RemoteError;

use super::router::{DesktopRouter, LineId, PhoneLines};

impl DesktopRouter {
    pub fn reject(&mut self, line: LineId) -> Vec<LineId> {
        let mut woken = Vec::new();
        let rejected = self
            .lines
            .get_mut(&line)
            .and_then(|state| state.channel.reject());
        if let Some(envelope) = rejected {
            self.forward(line, envelope, &mut woken);
        }
        woken
    }

    pub fn seal(&mut self, line: LineId, ciphertext: Vec<u8>) -> Option<Vec<u8>> {
        self.lines
            .get_mut(&line)
            .map(|state| state.channel.seal(ciphertext))
    }

    pub fn is_idle(&self, line: LineId) -> bool {
        self.lines.get(&line).map_or(0, |state| state.queue.len()) == 0
    }

    pub fn is_settled(&self, line: LineId) -> bool {
        self.lines
            .get(&line)
            .is_some_and(|state| state.channel.is_settled())
    }

    pub(crate) fn line_phone(&self, line: LineId) -> Option<PeerId> {
        self.lines.get(&line).map(|state| state.phone)
    }

    pub(crate) fn phones_mut(&mut self, phone: PeerId) -> Option<&mut PhoneLines> {
        self.phones.get_mut(&phone)
    }

    pub(crate) const fn finish_handshakes(&mut self, count: usize) {
        self.handshakes = self.handshakes.saturating_sub(count);
    }

    pub(crate) fn drop_line(&mut self, line: LineId) {
        self.lines.remove(&line);
    }

    pub(crate) fn drain_queue(&mut self, line: LineId) -> Vec<Envelope> {
        self.lines
            .get_mut(&line)
            .map(|state| state.queue.drain(..).collect())
            .unwrap_or_default()
    }

    pub(crate) fn forward_below(
        &mut self,
        line: LineId,
        envelope: Envelope,
        woken: &mut Vec<LineId>,
    ) {
        self.forward(line, envelope, woken);
    }

    pub(crate) fn fail_line(&mut self, line: LineId, error: RemoteError) {
        if let Some(state) = self.lines.get_mut(&line) {
            state.queue.clear();
            state.failed.get_or_insert(error);
        }
    }

    pub(crate) fn line_ids(&self) -> Vec<LineId> {
        let mut ids: Vec<LineId> = self.lines.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    pub fn settle(&mut self, line: LineId) {
        if let Some(state) = self.lines.get_mut(&line) {
            state.channel.settle();
        }
    }
}
