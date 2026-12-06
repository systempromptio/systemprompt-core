//! The session that outlives any one connection.
//!
//! It numbers every sequenced frame, keeps the ones the peer has not acked in
//! a bounded replay window, and after a reconnect resends exactly what the
//! peer reports missing. Within a connection Noise refuses tampered, replayed
//! and reordered messages; across connections the sequence numbers drop what
//! the peer already has and refuse gaps.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::VecDeque;

use crate::error::{MalformedPart, RemoteError, RemoteResult};
use crate::frame::{FRAME_MAX_PAYLOAD, Frame, FrameFlags, FrameKind, Outgoing};
use crate::ids::RemoteSessionId;
use crate::keys::PublicKey;
use crate::noise::Transport;

/// When to rekey, how much to keep for resume, and how often to acknowledge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionOptions {
    pub rekey_messages: u32,
    pub rekey_ms: u64,
    pub window_frames: usize,
    pub window_bytes: usize,
    pub ack_every: u32,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            rekey_messages: 10_000,
            rekey_ms: 10 * 60_000,
            window_frames: 4096,
            window_bytes: 16 * 1024 * 1024,
            ack_every: 32,
        }
    }
}

#[derive(Debug)]
struct Connection {
    transport: Transport,
    sent: u32,
    keyed_at: u64,
}

/// A session's sequence, replay window and current connection.
#[derive(Debug)]
pub struct Session {
    id: RemoteSessionId,
    remote_static: PublicKey,
    options: SessionOptions,
    next_seq: u32,
    received: u32,
    unacked: u32,
    pending: VecDeque<(u32, Outgoing)>,
    pending_bytes: usize,
    connection: Option<Connection>,
}

impl Session {
    pub const fn new(
        id: RemoteSessionId,
        remote_static: PublicKey,
        options: SessionOptions,
    ) -> Self {
        Self {
            id,
            remote_static,
            options,
            next_seq: 1,
            received: 0,
            unacked: 0,
            pending: VecDeque::new(),
            pending_bytes: 0,
            connection: None,
        }
    }

    pub const fn id(&self) -> &RemoteSessionId {
        &self.id
    }

    pub const fn remote_static(&self) -> PublicKey {
        self.remote_static
    }

    pub const fn options(&self) -> SessionOptions {
        self.options
    }

    // Why: the highest sequence number received in order.
    pub const fn received(&self) -> u32 {
        self.received
    }

    pub const fn is_attached(&self) -> bool {
        self.connection.is_some()
    }

    pub fn has_space(&self) -> bool {
        self.pending.len() < self.options.window_frames
            && self.pending_bytes < self.options.window_bytes
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    pub const fn ack_due(&self) -> bool {
        self.unacked > 0
    }

    pub const fn ack_overdue(&self) -> bool {
        self.unacked >= self.options.ack_every
    }

    // Why: None while detached; a sequenced frame then waits in the window, an
    // unsequenced one is dropped.
    pub fn send(&mut self, frame: Outgoing, now: u64) -> RemoteResult<Option<Vec<u8>>> {
        if frame.payload.len() > FRAME_MAX_PAYLOAD {
            return Err(RemoteError::malformed(MalformedPart::Frame, "too long"));
        }
        if frame.kind.is_unsequenced() {
            return self.seal(0, &frame, now);
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending_bytes += frame.payload.len();
        let sealed = self.seal(seq, &frame, now);
        self.pending.push_back((seq, frame));
        sealed
    }

    // Why: None is a duplicate the peer resent on resume.
    pub fn receive(&mut self, ciphertext: &[u8]) -> RemoteResult<Option<Frame>> {
        let connection = self
            .connection
            .as_mut()
            .ok_or_else(|| RemoteError::closed("detached"))?;
        let frame = Frame::decode(&connection.transport.decrypt(ciphertext)?)?;
        if frame.flags.contains(FrameFlags::REKEY) {
            connection.transport.rekey_receive();
        }
        if frame.ack >= self.next_seq {
            return Err(RemoteError::malformed(
                MalformedPart::Frame,
                "ack past what was sent",
            ));
        }
        self.release(frame.ack);
        if frame.seq == 0 {
            return Ok(Some(frame));
        }
        if frame.seq <= self.received {
            return Ok(None);
        }
        if frame.seq != self.received + 1 {
            return Err(RemoteError::Replay {
                expected: self.received + 1,
                found: frame.seq,
            });
        }
        self.received = frame.seq;
        self.unacked += 1;
        Ok(Some(frame))
    }

    // Why: with `confirm` an ack goes first, the reconnecting phone's proof that it
    // is live.
    pub fn attach(
        &mut self,
        transport: Transport,
        peer_received: u32,
        now: u64,
        confirm: bool,
    ) -> RemoteResult<Vec<Vec<u8>>> {
        if peer_received >= self.next_seq {
            return Err(RemoteError::resume_failed(
                "the peer reports frames this side never sent",
            ));
        }
        let oldest = self.pending.front().map_or(self.next_seq, |(seq, _)| *seq);
        if peer_received < oldest - 1 {
            return Err(RemoteError::resume_failed(
                "the replay window no longer holds what the peer is missing",
            ));
        }
        self.connection = Some(Connection {
            transport,
            sent: 0,
            keyed_at: now,
        });
        self.release(peer_received);
        let mut resend = Vec::with_capacity(self.pending.len() + 1);
        if confirm {
            let ack = Outgoing::session(FrameKind::Ack, Vec::new());
            resend.extend(self.seal(0, &ack, now)?);
        }
        let pending: Vec<(u32, Outgoing)> = self.pending.iter().cloned().collect();
        for (seq, frame) in &pending {
            resend.extend(self.seal(*seq, frame, now)?);
        }
        Ok(resend)
    }

    pub fn detach(&mut self) {
        self.connection = None;
    }

    fn release(&mut self, ack: u32) {
        while let Some((seq, frame)) = self.pending.front() {
            if *seq > ack {
                break;
            }
            self.pending_bytes -= frame.payload.len();
            self.pending.pop_front();
        }
    }

    // Why: every frame carries the current ack; the sender rekeys after the frame
    // that announces it.
    fn seal(&mut self, seq: u32, frame: &Outgoing, now: u64) -> RemoteResult<Option<Vec<u8>>> {
        let options = self.options;
        let received = self.received;
        let Some(connection) = self.connection.as_mut() else {
            return Ok(None);
        };
        let rekey = connection.sent + 1 >= options.rekey_messages
            || now.saturating_sub(connection.keyed_at) >= options.rekey_ms;
        let flags = if rekey {
            frame.flags.with(FrameFlags::REKEY)
        } else {
            frame.flags
        };
        let plaintext = Frame {
            kind: frame.kind,
            flags,
            stream: frame.stream,
            seq,
            ack: received,
            payload: frame.payload.clone(),
        }
        .encode();
        self.unacked = 0;
        let sealed = connection.transport.encrypt(&plaintext)?;
        connection.sent += 1;
        if rekey {
            connection.transport.rekey_send();
            connection.sent = 0;
            connection.keyed_at = now;
        }
        Ok(Some(sealed))
    }
}
