//! A session and its streams, attached to at most one connection at a time.
//!
//! Sealing happens here in one place, so ciphertexts leave in nonce order and
//! a rekey stays with the frame that announces it. Control frames never wait
//! for room in the replay window: the reader sends them, and a reader waiting
//! on a window only its own acks can drain would deadlock both sides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::VecDeque;

use crate::error::{RemoteError, RemoteResult};
use crate::frame::{Frame, FrameKind, Outgoing};
use crate::mux::Mux;
use crate::session::{Established, Session};

/// A session, its multiplexer and the connection generation it is attached to.
#[derive(Debug)]
pub struct Peer {
    session: Session,
    mux: Mux,
    generation: u64,
    connected: bool,
    closed: Option<RemoteError>,
    held: VecDeque<Outgoing>,
}

impl Peer {
    // Why: a session a handshake already attached (a pairing) starts connected, as
    // generation 1.
    pub fn new(session: Session, initiator: bool) -> Self {
        let connected = session.is_attached();
        Self {
            session,
            mux: Mux::new(initiator),
            generation: u64::from(connected),
            connected,
            closed: None,
            held: VecDeque::new(),
        }
    }

    pub const fn session(&self) -> &Session {
        &self.session
    }

    pub const fn mux(&self) -> &Mux {
        &self.mux
    }

    pub const fn mux_mut(&mut self) -> &mut Mux {
        &mut self.mux
    }

    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    pub const fn closed(&self) -> Option<&RemoteError> {
        self.closed.as_ref()
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    // Why: frames that wait for room in the replay window; the host flushes again
    // once acks free it.
    pub fn held(&self) -> usize {
        self.held.len()
    }

    // Why: seals what the mux and the peer queued, in order; sequenced frames wait
    // while the window is full.
    pub fn flush(&mut self, now: u64) -> RemoteResult<Vec<Vec<u8>>> {
        while let Some(frame) = self.mux.poll_outgoing() {
            self.held.push_back(frame);
        }
        if self.closed.is_some() {
            self.held.clear();
            return Ok(Vec::new());
        }
        let mut sealed = Vec::new();
        let mut waiting = VecDeque::new();
        while let Some(frame) = self.held.pop_front() {
            if !frame.kind.is_control() && (!waiting.is_empty() || !self.session.has_space()) {
                waiting.push_back(frame);
                continue;
            }
            if let Some(bytes) = self.session.send(frame, now)? {
                sealed.push(bytes);
            }
        }
        self.held = waiting;
        Ok(sealed)
    }

    pub fn write(&mut self, frame: Outgoing, now: u64) -> RemoteResult<Vec<Vec<u8>>> {
        if let Some(error) = &self.closed {
            return Err(error.clone());
        }
        self.held.push_back(frame);
        self.flush(now)
    }

    // Why: closes the session for good, telling the peer why; the reason is cut to
    // 200 characters.
    pub fn close(&mut self, reason: &str, now: u64) -> RemoteResult<Vec<Vec<u8>>> {
        if self.closed.is_some() {
            return Ok(Vec::new());
        }
        let payload: String = reason.chars().take(200).collect();
        let sealed = self.write(
            Outgoing::session(FrameKind::Close, payload.into_bytes()),
            now,
        )?;
        self.shut(RemoteError::closed(reason));
        Ok(sealed)
    }

    // Why: what the peer is missing goes out before any new frame; the result is
    // the new generation and those bytes.
    pub fn attach(
        &mut self,
        established: Established,
        now: u64,
    ) -> RemoteResult<(u64, Vec<Vec<u8>>)> {
        if let Some(error) = &self.closed {
            return Err(error.clone());
        }
        let mut sealed = established.attach(&mut self.session, now)?;
        self.generation += 1;
        self.connected = true;
        sealed.extend(self.flush(now)?);
        Ok((self.generation, sealed))
    }

    // Why: an older generation is already gone, so its reader can neither detach
    // nor feed the current one.
    pub fn detach(&mut self, generation: u64) -> bool {
        if generation != self.generation || !self.connected {
            return false;
        }
        self.connected = false;
        self.session.detach();
        true
    }

    // Why: opens one transport message, dispatches its frame and returns what to
    // send back.
    pub fn deliver(&mut self, ciphertext: &[u8], now: u64) -> RemoteResult<Vec<Vec<u8>>> {
        if let Some(frame) = self.session.receive(ciphertext)? {
            self.dispatch(frame);
        }
        if self.session.ack_overdue() && self.closed.is_none() {
            self.held
                .push_back(Outgoing::session(FrameKind::Ack, Vec::new()));
        }
        self.flush(now)
    }

    // Why: the reader caught up; an ack goes out so a sender is never left waiting
    // on a quiet channel.
    pub fn ack_if_due(&mut self, now: u64) -> RemoteResult<Vec<Vec<u8>>> {
        if !self.session.ack_due() || self.closed.is_some() {
            return Ok(Vec::new());
        }
        self.write(Outgoing::session(FrameKind::Ack, Vec::new()), now)
    }

    fn dispatch(&mut self, frame: Frame) {
        match frame.kind {
            FrameKind::Ping => self
                .held
                .push_back(Outgoing::session(FrameKind::Pong, frame.payload)),
            FrameKind::Close => {
                let reason =
                    String::from_utf8(frame.payload).unwrap_or_else(|_| "unknown".to_owned());
                self.shut(RemoteError::closed(reason));
            },
            _ if frame.stream == 0 => {},
            _ => self.mux.receive(frame),
        }
    }

    fn shut(&mut self, error: RemoteError) {
        self.mux.close(&error);
        self.closed = Some(error);
        self.held.clear();
        let generation = self.generation;
        self.detach(generation);
    }
}
