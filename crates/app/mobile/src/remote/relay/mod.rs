//! [`RelayDesktopLink`]: the phone's [`DesktopLink`] over the relay and the
//! protocol crate.
//!
//! Pairing claims the code's one-time relay token for a device credential
//! (a phone signed in through the relay already holds one), opens the relay's
//! device socket and runs the Noise XX pairing to the key in the code. A later
//! connect dials again and runs IK to the pinned key, resuming the session
//! while the desktop holds it and starting a new one when it does not; a
//! desktop that answers under another key, or no longer knows the phone, is
//! [`LinkFault::KeyMismatch`]. Once connected a driver task owns the socket:
//! requests go out as streams, model events come back on one stream, sends
//! are paced, and a close is reported as [`LinkEvent::Closed`] with the
//! relay's code. A revoked close forgets the kept desktop.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod driver;
mod exports;
mod faults;
mod handshakes;
mod kept;
mod streams;
mod unpair;
pub(super) mod vault;
mod web;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

pub use access::{
    PersonToken, PhoneRelayEnd, PhoneRelaySocket, RelayAccess, RelayClaim, RelayClaimed,
    RelayRefusalBody,
};
pub use exports::relay_remote_control;
pub use kept::{DesktopVault, KeptDesktop, MemoryDesktopVault};
pub use streams::{EVENTS_PATH, REQUEST_PATH};
use systemprompt_remote::error::RemoteError;
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::peer::Peer;
use systemprompt_remote::phone::{PhoneChannel, pair_phone};
use systemprompt_remote::session::{PairInput, SessionOptions};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Mutex, oneshot};
use tokio::task::JoinHandle;
pub use web::WebRelay;

use self::driver::{LinkCommand, LinkDriver, ParkedSession, now_ms};
use self::faults::{link_fault, reconnect_fault};
use self::streams::EventSlot;
use super::link::{LinkEvent, LinkFault, RemoteAnswer, RemoteRequest};
use super::pairing::DesktopPairing;
use crate::runtime;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
#[derive(Debug)]
struct LinkLive {
    commands: UnboundedSender<LinkCommand>,
    task: JoinHandle<ParkedSession>,
}

#[derive(Debug, Default)]
struct LinkHeld {
    live: Option<LinkLive>,
    parked: ParkedSession,
}

/// The phone's link to its paired desktop through the relay.
pub struct RelayDesktopLink {
    access: Arc<dyn RelayAccess>,
    vault: Arc<dyn DesktopVault>,
    credential: Option<String>,
    person: Option<Arc<dyn PersonToken>>,
    handshake_timeout: Duration,
    held: Mutex<LinkHeld>,
    events_in: UnboundedSender<EventSlot>,
    events: Mutex<UnboundedReceiver<EventSlot>>,
}

impl fmt::Debug for RelayDesktopLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelayDesktopLink")
            .field("access", &self.access)
            .field("vault", &self.vault)
            .finish_non_exhaustive()
    }
}

impl RelayDesktopLink {
    #[must_use]
    pub fn new(access: Arc<dyn RelayAccess>, vault: Arc<dyn DesktopVault>) -> Self {
        let (events_in, events) = unbounded_channel();
        Self {
            access,
            vault,
            credential: None,
            person: None,
            handshake_timeout: HANDSHAKE_TIMEOUT,
            held: Mutex::new(LinkHeld::default()),
            events_in,
            events: Mutex::new(events),
        }
    }

    // Why: a phone signed in through the relay's mobile sign-in already holds an
    // `sprm1_` credential, so a code without a relay token pairs with it.
    #[must_use]
    pub fn with_credential(mut self, credential: String) -> Self {
        self.credential = Some(credential);
        self
    }

    #[must_use]
    pub const fn with_handshake_timeout(mut self, timeout: Duration) -> Self {
        self.handshake_timeout = timeout;
        self
    }

    #[must_use]
    pub fn is_paired(&self) -> bool {
        self.vault.open().is_ok_and(|kept| kept.is_some())
    }

    fn start(
        &self,
        held: &mut LinkHeld,
        (socket, peer, channel): (PhoneRelaySocket, Peer, PhoneChannel),
        resumed: Option<u32>,
    ) -> Result<(), LinkFault> {
        let runtime = runtime::runtime().map_err(|error| {
            tracing::warn!(%error, "no runtime to run the link on");
            LinkFault::Network
        })?;
        let (commands, inbox) = unbounded_channel();
        let driver = LinkDriver {
            socket,
            peer,
            channel,
            commands: inbox,
            events: self.events_in.clone(),
            vault: Arc::clone(&self.vault),
            resumed,
        };
        held.live = Some(LinkLive {
            commands,
            task: runtime.spawn(driver.run()),
        });
        Ok(())
    }

    // Why: a live driver is stopped (told to close the session first when a
    // reason is given) and what it parked is kept for the next connect.
    async fn halt(held: &mut LinkHeld, reason: Option<&'static str>) {
        let Some(live) = held.live.take() else {
            return;
        };
        if let Some(reason) = reason {
            // Why: discard-ok: a driver that already ended has nothing to close.
            let _ended = live.commands.send(LinkCommand::Close(reason));
        }
        drop(live.commands);
        held.parked = match live.task.await {
            Ok(parked) => parked,
            Err(error) => {
                tracing::warn!(%error, "the link's driver ended without parking its session");
                ParkedSession::default()
            },
        };
    }

    fn drain_stale_events(&self) {
        if let Ok(mut events) = self.events.try_lock() {
            while events.try_recv().is_ok() {}
        }
    }

    async fn pair_now(&self, pairing: &DesktopPairing, phone_name: &str) -> Result<(), LinkFault> {
        let mut held = self.held.lock().await;
        Self::halt(&mut held, Some("unpaired")).await;
        held.parked = ParkedSession::default();
        self.drain_stale_events();
        let key = KeyPair::generate().map_err(|error| link_fault(&error))?;
        let (credential, device) = self.credential_for(pairing, &key, phone_name).await?;
        let instance = pairing.instance();
        let mut socket = self
            .access
            .dial(&instance, &credential, key.public.peer_id())
            .await?;
        let input = PairInput {
            static_key: &key,
            pairing: pairing.pairing(),
            now: now_ms(),
            options: SessionOptions::default(),
            versions: None,
        };
        let (peer, channel) =
            tokio::time::timeout(self.handshake_timeout, pair_phone(&mut socket, input))
                .await
                .map_err(|_late| LinkFault::Handshake)?
                .map_err(|error| link_fault(&error))?;
        self.vault.keep(&KeptDesktop {
            instance,
            desktop_key: pairing.pairing().desktop_key,
            phone_key: key,
            credential,
            device,
        })?;
        self.start(&mut held, (socket, peer, channel), None)?;
        drop(held);
        Ok(())
    }

    async fn connect_now(&self) -> Result<(), LinkFault> {
        let mut held = self.held.lock().await;
        if held
            .live
            .as_ref()
            .is_some_and(|live| !live.task.is_finished())
        {
            return Ok(());
        }
        Self::halt(&mut held, None).await;
        let kept = self.vault.open()?.ok_or(LinkFault::NotPaired)?;
        let mut socket = self
            .access
            .dial(
                &kept.instance,
                &kept.credential,
                kept.phone_key.public.peer_id(),
            )
            .await?;
        let mut parked = std::mem::take(&mut held.parked);
        if parked
            .peer
            .as_ref()
            .is_some_and(|peer| peer.closed().is_some())
        {
            parked = ParkedSession::default();
        }
        let channel = match self.reconnect(&mut socket, &kept, &mut parked.peer).await {
            Err(RemoteError::ResumeFailed { .. }) => {
                parked = ParkedSession::default();
                self.reconnect(&mut socket, &kept, &mut parked.peer).await
            },
            other => other,
        };
        let channel = match channel {
            Ok(channel) => channel,
            Err(error) => {
                held.parked = parked;
                return Err(reconnect_fault(&error));
            },
        };
        let peer = parked.peer.take().ok_or(LinkFault::ResumeFailed)?;
        self.start(&mut held, (socket, peer, channel), parked.events)?;
        drop(held);
        Ok(())
    }

    async fn call_now(&self, request: RemoteRequest) -> Result<RemoteAnswer, LinkFault> {
        let commands = {
            let held = self.held.lock().await;
            held.live
                .as_ref()
                .filter(|live| !live.task.is_finished())
                .map(|live| live.commands.clone())
        };
        let commands = commands.ok_or(LinkFault::Network)?;
        let (reply, answer) = oneshot::channel();
        commands
            .send(LinkCommand::Call { request, reply })
            .map_err(|error| {
                tracing::debug!(%error, "the link's driver has ended");
                LinkFault::Network
            })?;
        answer.await.unwrap_or(Err(LinkFault::Network))
    }

    async fn next_now(&self) -> Result<Option<LinkEvent>, LinkFault> {
        match self.events.lock().await.recv().await {
            Some(Some(slot)) => slot.map(Some),
            Some(None) | None => Ok(None),
        }
    }

    async fn forget_now(&self) -> Result<(), LinkFault> {
        let mut held = self.held.lock().await;
        Self::halt(&mut held, Some("unpaired")).await;
        held.parked = ParkedSession::default();
        drop(held);
        self.revoke_kept().await;
        self.vault.forget()?;
        // Why: discard-ok: no follower left means no one to end.
        let _gone = self.events_in.send(None);
        Ok(())
    }
}
