//! In-process routing between the live tunnels of each person.
//!
//! Everything is keyed by `(user, peer id)`, so an envelope can only reach a
//! socket of the sender's own person, and only the other kind of end: a phone
//! talks to desktops, a desktop to phones. An envelope for a known peer that
//! is not connected is held in the ring of the desktop end of the pair and
//! delivered, in order, before anything live when that peer attaches. Routing
//! never awaits under the lock, and one sender's envelopes go through one
//! bounded queue per recipient, so order per `(from, to)` pair holds.
//!
//! The hub tells a person's desktops when one of their phones attaches or
//! goes away, with a presence frame ([`crate::envelope::presence`]) on the
//! same queue as the envelopes, so a desktop sees a phone's last envelope
//! before its departure. Other members reach a person's desktops through the
//! change hint ([`RelayHub::notify_user_desktops`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod control;
mod inner;
pub mod rate;
pub mod ring;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use bytes::Bytes;
use systemprompt_identifiers::UserId;
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::mpsc::{self};

pub use control::{RelayCloseReason, TunnelControl};
pub use rate::RelayRateLimiter;
pub use ring::EnvelopeRing;

use inner::{HubState, Key, Known, Slot};

use crate::config::RingLimits;
use crate::envelope::{PresenceEvent, changed};
use crate::ids::{PeerId, PeerKind, RelayDeviceId};

pub type ConnId = u64;

/// One authenticated end of a tunnel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayEndpoint {
    pub user: UserId,
    pub peer: PeerId,
    pub device: RelayDeviceId,
    pub kind: PeerKind,
}

/// A tunnel's receiving side, handed to its socket loop.
#[derive(Debug)]
pub struct RelayAttachment {
    pub conn: ConnId,
    pub rx: mpsc::Receiver<Bytes>,
    pub control: Arc<TunnelControl>,
    pub flushed: usize,
}

/// What became of one routed envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Routed {
    Delivered,
    Held,
    Dropped(DropReason),
}

/// Why an envelope was neither delivered nor held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    ToSelf,
    UnknownPeer,
    SameKind,
    NotHeld,
}

/// The relay's routing table, one per process.
#[derive(Debug)]
pub struct RelayHub {
    state: Mutex<HubState>,
    ring: RingLimits,
    queue: usize,
    next: AtomicU64,
}

impl RelayHub {
    #[must_use]
    pub fn new(ring: RingLimits, queue: usize) -> Self {
        Self {
            state: Mutex::new(HubState::default()),
            ring,
            queue: queue.max(1),
            next: AtomicU64::new(1),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn attach(&self, endpoint: &RelayEndpoint, now: Instant) -> Option<RelayAttachment> {
        let control = Arc::new(TunnelControl::default());
        let conn = self.next.fetch_add(1, Ordering::Relaxed);
        let key = Key::of(&endpoint.user, endpoint.peer);
        let mut state = self.lock();
        if state.revoked.contains(&endpoint.device) {
            return None;
        }
        let held = state.take_held(endpoint, now);
        let (tx, rx) = mpsc::channel(self.queue + held.len());
        let flushed = held.len();
        for envelope in held {
            if tx.try_send(envelope).is_err() {
                break;
            }
        }
        state.known.insert(
            key.clone(),
            Known {
                device: endpoint.device,
                kind: endpoint.kind,
            },
        );
        let replaced = state.live.insert(
            key.clone(),
            Slot {
                conn,
                device: endpoint.device,
                kind: endpoint.kind,
                tx,
                control: Arc::clone(&control),
            },
        );
        match endpoint.kind {
            PeerKind::Phone => {
                state.tell_desktops(&endpoint.user, endpoint.peer, PresenceEvent::Connected);
            },
            PeerKind::Desktop => state.tell_desktop_who_is_on(&key),
        }
        drop(state);
        if let Some(old) = replaced {
            old.control.close(RelayCloseReason::Replaced);
        }
        Some(RelayAttachment {
            conn,
            rx,
            control,
            flushed,
        })
    }

    pub fn detach(
        &self,
        endpoint: &RelayEndpoint,
        conn: ConnId,
        rx: &mut mpsc::Receiver<Bytes>,
    ) -> usize {
        let key = Key::of(&endpoint.user, endpoint.peer);
        let mut state = self.lock();
        match state.live.get(&key).map(|slot| slot.conn == conn) {
            Some(true) => {
                state.remove(&key);
            },
            Some(false) => return 0,
            None => {},
        }
        if state.revoked.contains(&endpoint.device) {
            return 0;
        }
        state.recover(endpoint, rx, self.ring, Instant::now())
    }

    pub fn route(&self, from: &RelayEndpoint, to: PeerId, envelope: Bytes, now: Instant) -> Routed {
        if to == from.peer {
            return Routed::Dropped(DropReason::ToSelf);
        }
        let key = Key::of(&from.user, to);
        let mut state = self.lock();
        let Some(known) = state.known.get(&key).copied() else {
            return Routed::Dropped(DropReason::UnknownPeer);
        };
        if known.kind == from.kind {
            return Routed::Dropped(DropReason::SameKind);
        }
        let sent = match state.live.get(&key) {
            Some(slot) => slot.tx.try_send(envelope),
            None => Err(TrySendError::Closed(envelope)),
        };
        let envelope = match sent {
            Ok(()) => return Routed::Delivered,
            Err(TrySendError::Full(envelope)) => {
                if let Some(slot) = state.remove(&key) {
                    slot.control.close(RelayCloseReason::SlowConsumer);
                }
                envelope
            },
            Err(TrySendError::Closed(envelope)) => {
                state.remove(&key);
                envelope
            },
        };
        let owner = if from.kind == PeerKind::Desktop {
            Key::of(&from.user, from.peer)
        } else {
            key
        };
        let ring = self.ring;
        let held = state
            .rings
            .entry(owner)
            .or_insert_with(|| EnvelopeRing::new(ring))
            .push(to, envelope, now);
        drop(state);
        if held {
            Routed::Held
        } else {
            Routed::Dropped(DropReason::NotHeld)
        }
    }

    // Why: a desktop whose queue is full misses the hint rather than being
    // closed as a slow consumer: the hint is advisory and the desktop polls.
    pub fn notify_user_desktops(&self, user: &UserId, except: Option<PeerId>, kind: &str) -> usize {
        let state = self.lock();
        state
            .live
            .iter()
            .filter(|(key, slot)| {
                &key.user == user && slot.kind == PeerKind::Desktop && Some(key.peer) != except
            })
            .filter(|(key, slot)| {
                slot.tx
                    .try_send(Bytes::from(changed(key.peer, kind)))
                    .is_ok()
            })
            .count()
    }

    pub fn revoke(&self, device: RelayDeviceId) -> usize {
        self.lock().revoke(device, Instant::now())
    }

    pub fn sweep_rings(&self, now: Instant) {
        self.lock().rings.retain(|_, ring| {
            ring.expire(now);
            !ring.is_empty()
        });
    }

    pub fn rings(&self) -> usize {
        self.lock().rings.len()
    }

    pub fn is_online(&self, device: RelayDeviceId) -> bool {
        self.lock().live.values().any(|slot| slot.device == device)
    }

    pub fn tunnels(&self) -> usize {
        self.lock().live.len()
    }

    pub fn held(&self, user: &UserId, desktop: PeerId) -> usize {
        self.lock()
            .rings
            .get(&Key::of(user, desktop))
            .map_or(0, EnvelopeRing::len)
    }
}
