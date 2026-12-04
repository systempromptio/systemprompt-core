//! The phone's end over a relay link: pair, reconnect, then pump.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::channel::{ChannelLine, LineEnd, LineVerdict};
use crate::envelope::Envelope;
use crate::error::RemoteResult;
use crate::keys::{KeyPair, PublicKey};
use crate::peer::Peer;
use crate::protocol::RemoteProtocol;
use crate::session::{
    PairInput, ReconnectInput, ResumeRequest, SessionOptions, Wire, pair, reconnect,
};
use crate::socket::RelayLink;

/// A phone channel's envelopes read and written over the host's relay link.
#[derive(Debug)]
pub struct PhoneWire<'a, L> {
    relay: &'a mut L,
    channel: &'a mut ChannelLine,
}

impl<'a, L: RelayLink> PhoneWire<'a, L> {
    pub const fn new(relay: &'a mut L, channel: &'a mut ChannelLine) -> Self {
        Self { relay, channel }
    }
}

impl<L: RelayLink> Wire for PhoneWire<'_, L> {
    async fn send(&mut self, message: Vec<u8>) -> RemoteResult<()> {
        let bytes = self.channel.seal(message);
        self.relay.send(bytes).await
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        loop {
            let bytes = self.relay.receive().await?;
            let Ok(envelope) = Envelope::decode(&bytes) else {
                continue;
            };
            match self.channel.accept(envelope) {
                LineVerdict::Deliver(ciphertext) => return Ok(ciphertext),
                LineVerdict::Fail(error) => return Err(error),
                LineVerdict::Skip | LineVerdict::Forward(_) => {},
            }
        }
    }

    fn rejects(&self) -> bool {
        true
    }

    fn reject(&mut self) {
        self.channel.reject();
    }
}

/// The phone's current channel and the connection generation it feeds.
#[derive(Debug, Clone)]
pub struct PhoneChannel {
    pub line: ChannelLine,
    pub generation: u64,
}

impl PhoneChannel {
    pub fn new(static_key: &KeyPair, desktop_key: &PublicKey) -> Self {
        Self {
            line: ChannelLine::new(
                static_key.public.peer_id(),
                desktop_key.peer_id(),
                LineEnd::Phone,
            ),
            generation: 0,
        }
    }

    pub fn seal_all(&mut self, sealed: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        sealed
            .into_iter()
            .map(|ciphertext| self.line.seal(ciphertext))
            .collect()
    }

    // Why: one relay message in, the envelopes to send back out. Until a message
    // authenticates, one that fails to decrypt is a straggler of the replaced
    // channel and is skipped.
    pub fn deliver(
        &mut self,
        peer: &mut Peer,
        bytes: &[u8],
        now: u64,
    ) -> RemoteResult<Vec<Vec<u8>>> {
        let Ok(envelope) = Envelope::decode(bytes) else {
            return Ok(Vec::new());
        };
        match self.line.accept(envelope) {
            LineVerdict::Deliver(ciphertext) => match peer.deliver(&ciphertext, now) {
                Ok(sealed) => {
                    self.line.settle();
                    Ok(self.seal_all(sealed))
                },
                Err(error) if error.is_decrypt() && !self.line.is_settled() => {
                    self.line.reject();
                    Ok(Vec::new())
                },
                Err(error) => Err(error),
            },
            LineVerdict::Fail(error) => Err(error),
            LineVerdict::Skip | LineVerdict::Forward(_) => Ok(Vec::new()),
        }
    }
}

// Why: pairs with the desktop in the QR over a fresh relay link; the verdict
// authenticated the channel.
pub async fn pair_phone<L: RelayLink>(
    link: &mut L,
    input: PairInput<'_>,
) -> RemoteResult<(Peer, PhoneChannel)> {
    let mut channel = PhoneChannel::new(input.static_key, &input.pairing.desktop_key);
    let session = pair(&mut PhoneWire::new(link, &mut channel.line), input).await?;
    channel.line.settle();
    let peer = Peer::new(session, true);
    channel.generation = peer.generation();
    Ok((peer, channel))
}

/// What a phone reconnect needs besides the link and the peer it resumes.
#[derive(Debug, Clone)]
pub struct PhoneReconnect<'a> {
    pub protocol: &'a RemoteProtocol,
    pub static_key: &'a KeyPair,
    pub desktop_key: PublicKey,
    pub versions: Option<Vec<u32>>,
    pub options: SessionOptions,
    pub now: u64,
}

// Why: with a peer, resumes its session (its open streams carry on); otherwise
// starts a new one into `peer`.
pub async fn reconnect_phone<L: RelayLink>(
    link: &mut L,
    request: PhoneReconnect<'_>,
    peer: &mut Option<Peer>,
) -> RemoteResult<PhoneChannel> {
    let mut channel = PhoneChannel::new(request.static_key, &request.desktop_key);
    let resume = peer.as_ref().map(|peer| ResumeRequest {
        session: peer.session().id().clone(),
        received: peer.session().received(),
    });
    let input = ReconnectInput {
        protocol: request.protocol,
        static_key: request.static_key,
        desktop_key: request.desktop_key,
        resume,
        versions: request.versions,
    };
    let established = reconnect(&mut PhoneWire::new(link, &mut channel.line), input).await?;
    let (generation, sealed) = if let Some(current) = peer.as_mut() {
        current.attach(established, request.now)?
    } else {
        let mut fresh = Peer::new(established.new_session(request.options), true);
        let attached = fresh.attach(established, request.now)?;
        *peer = Some(fresh);
        attached
    };
    channel.generation = generation;
    for bytes in channel.seal_all(sealed) {
        link.send(bytes).await?;
    }
    Ok(channel)
}
