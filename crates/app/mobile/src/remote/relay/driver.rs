//! The task that owns a connected link: the relay socket, the peer and its
//! channel, the pacer and the streams.
//!
//! It waits on the socket and on the link's commands at once. A message from
//! the relay is opened by the channel and dispatched by the peer; what the
//! peer then has to send is sealed, paced and written. It ends when the socket
//! closes, the session closes, the protocol fails or the link drops it, and
//! hands back the peer (detached) so the next connect can resume it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use systemprompt_remote::error::{RemoteError, RemoteResult};
use systemprompt_remote::peer::Peer;
use systemprompt_remote::phone::PhoneChannel;
use systemprompt_remote::socket::{DEFAULT_PACE, Pacer};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::access::PhoneRelaySocket;
use super::faults::{is_revoked, link_fault, relay_close, session_close};
use super::kept::DesktopVault;
use super::streams::{EventSlot, PhoneStreams, Reply};
use crate::remote::link::{LinkEvent, LinkFault, RemoteRequest};

const ABNORMAL: u16 = 1006;

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

#[derive(Debug)]
pub(super) enum LinkCommand {
    Call {
        request: RemoteRequest,
        reply: Reply,
    },
    Close(&'static str),
}

#[derive(Debug, Default)]
pub(super) struct ParkedSession {
    pub(super) peer: Option<Peer>,
    pub(super) events: Option<u32>,
}

#[derive(Debug)]
enum DriverEnd {
    Socket(RemoteError),
    Session,
    Fault(RemoteError),
    Dropped,
    Closed,
}

#[derive(Debug)]
pub(super) struct LinkDriver {
    pub(super) socket: PhoneRelaySocket,
    pub(super) peer: Peer,
    pub(super) channel: PhoneChannel,
    pub(super) commands: UnboundedReceiver<LinkCommand>,
    pub(super) events: UnboundedSender<EventSlot>,
    pub(super) vault: Arc<dyn DesktopVault>,
    pub(super) resumed: Option<u32>,
}

#[derive(Debug)]
struct DriverState {
    link: LinkDriver,
    pacer: Pacer,
    streams: PhoneStreams,
}

impl LinkDriver {
    pub(super) async fn run(self) -> ParkedSession {
        let streams = PhoneStreams::resumed(self.resumed);
        let mut running = DriverState {
            link: self,
            pacer: Pacer::new(DEFAULT_PACE, now_ms()),
            streams,
        };
        let ended = running.serve().await;
        running.end(ended)
    }
}

fn ended_by(error: RemoteError) -> DriverEnd {
    if relay_close(&error).is_some() {
        DriverEnd::Socket(error)
    } else {
        DriverEnd::Fault(error)
    }
}

impl DriverState {
    async fn serve(&mut self) -> DriverEnd {
        if let Err(error) = self.open_events().await {
            return ended_by(error);
        }
        loop {
            let step = tokio::select! {
                inbound = self.link.socket.inbound.recv() => match inbound {
                    Some(Ok(bytes)) => self.inbound(&bytes).await,
                    Some(Err(error)) => return DriverEnd::Socket(error),
                    None => return DriverEnd::Socket(RemoteError::closed("relay:1006")),
                },
                command = self.link.commands.recv() => match command {
                    Some(LinkCommand::Call { request, reply }) => self.call(&request, reply).await,
                    Some(LinkCommand::Close(reason)) => {
                        self.close(reason).await;
                        return DriverEnd::Closed;
                    },
                    None => return DriverEnd::Dropped,
                },
            };
            if let Err(error) = step {
                return ended_by(error);
            }
            if self.link.peer.closed().is_some() {
                return DriverEnd::Session;
            }
        }
    }

    async fn open_events(&mut self) -> RemoteResult<()> {
        self.streams.open_events(self.link.peer.mux_mut())?;
        self.flush().await
    }

    async fn call(&mut self, request: &RemoteRequest, reply: Reply) -> RemoteResult<()> {
        self.streams.call(self.link.peer.mux_mut(), request, reply);
        self.flush().await
    }

    async fn inbound(&mut self, bytes: &[u8]) -> RemoteResult<()> {
        let back = self
            .link
            .channel
            .deliver(&mut self.link.peer, bytes, now_ms())?;
        self.send_all(back).await?;
        let mut reopen = false;
        while let Some(event) = self.link.peer.mux_mut().poll_event() {
            reopen |= self
                .streams
                .event(self.link.peer.mux_mut(), event, &self.link.events);
        }
        if reopen && self.link.peer.closed().is_none() {
            self.streams.open_events(self.link.peer.mux_mut())?;
        }
        self.flush().await
    }

    async fn flush(&mut self) -> RemoteResult<()> {
        let now = now_ms();
        let mut sealed = self.link.peer.flush(now)?;
        sealed.extend(self.link.peer.ack_if_due(now)?);
        let envelopes = self.link.channel.seal_all(sealed);
        self.send_all(envelopes).await
    }

    // Why: every envelope waits for the pacer, so the phone stays under the
    // relay's envelope and byte budgets instead of being closed with 1008.
    async fn send_all(&mut self, envelopes: Vec<Vec<u8>>) -> RemoteResult<()> {
        for bytes in envelopes {
            while let Err(wait) = self.pacer.admit(bytes.len(), now_ms()) {
                tokio::time::sleep(Duration::from_millis(wait)).await;
            }
            self.link
                .socket
                .outbound
                .send(bytes)
                .await
                .map_err(|error| {
                    tracing::debug!(%error, "the relay socket is gone");
                    RemoteError::closed("relay:1006")
                })?;
        }
        Ok(())
    }

    async fn close(&mut self, reason: &str) {
        let sent = match self.link.peer.close(reason, now_ms()) {
            Ok(sealed) => {
                let envelopes = self.link.channel.seal_all(sealed);
                self.send_all(envelopes).await
            },
            Err(error) => Err(error),
        };
        if let Err(error) = sent {
            tracing::debug!(%error, "the close did not reach the desktop");
        }
    }

    fn tell(&self, slot: Result<LinkEvent, LinkFault>) {
        // Why: discard-ok: no listener left means no one to tell.
        let _gone = self.link.events.send(Some(slot));
    }

    fn forget(&self) {
        if let Err(fault) = self.link.vault.forget() {
            tracing::warn!(%fault, "a revoked desktop could not be forgotten");
        }
    }

    fn end(mut self, ended: DriverEnd) -> ParkedSession {
        let fault = match &ended {
            DriverEnd::Socket(error) => LinkFault::Closed {
                code: relay_close(error).unwrap_or(ABNORMAL),
            },
            DriverEnd::Fault(error) => link_fault(error),
            DriverEnd::Session | DriverEnd::Dropped | DriverEnd::Closed => {
                LinkFault::Closed { code: 1000 }
            },
        };
        self.streams.fail_all(self.link.peer.mux_mut(), fault);
        let generation = self.link.channel.generation;
        self.link.peer.detach(generation);
        match ended {
            DriverEnd::Socket(error) => {
                let code = relay_close(&error).unwrap_or(ABNORMAL);
                if is_revoked(code) {
                    self.forget();
                }
                self.tell(Ok(LinkEvent::Closed {
                    code,
                    reason: error.to_string(),
                }));
                self.parked()
            },
            DriverEnd::Session => {
                let reason = self
                    .link
                    .peer
                    .closed()
                    .map_or_else(String::new, ToString::to_string);
                let code = session_close(&reason);
                if is_revoked(code) {
                    self.forget();
                }
                self.tell(Ok(LinkEvent::Closed { code, reason }));
                ParkedSession::default()
            },
            DriverEnd::Fault(_) => {
                self.tell(Err(fault));
                ParkedSession::default()
            },
            DriverEnd::Dropped => self.parked(),
            DriverEnd::Closed => ParkedSession::default(),
        }
    }

    fn parked(self) -> ParkedSession {
        ParkedSession {
            events: self.streams.events(),
            peer: Some(self.link.peer),
        }
    }
}
