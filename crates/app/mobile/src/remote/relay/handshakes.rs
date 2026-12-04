//! The link's dial-time steps: the credential a pairing dials with, the XX
//! pairing to the key in the code and the IK reconnect to the pinned desktop
//! key, each handshake bounded in time and spoken in the host's protocol.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DeviceId;
use systemprompt_remote::error::RemoteError;
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::peer::Peer;
use systemprompt_remote::phone::{PhoneChannel, PhoneReconnect, pair_phone, reconnect_phone};
use systemprompt_remote::session::{PairInput, SessionOptions};

use super::RelayDesktopLink;
use super::access::{PhoneRelaySocket, RelayClaim};
use super::driver::now_ms;
use super::faults::link_fault;
use super::kept::KeptDesktop;
use crate::remote::link::{LinkFault, PairingRejection};
use crate::remote::pairing::DesktopPairing;

impl RelayDesktopLink {
    pub(super) async fn credential_for(
        &self,
        pairing: &DesktopPairing,
        key: &KeyPair,
        phone_name: &str,
    ) -> Result<(String, Option<DeviceId>), LinkFault> {
        let Some(token) = pairing.relay_token() else {
            let credential = self.credential.clone().ok_or(LinkFault::PairingRejected {
                rejection: PairingRejection::Token,
            })?;
            return Ok((credential, None));
        };
        let claim = RelayClaim {
            token: token.to_owned(),
            peer_id: key.public.peer_id(),
            name: phone_name.to_owned(),
        };
        let claimed = self.access.claim(&pairing.instance(), claim).await?;
        Ok((claimed.credential, Some(claimed.device_id)))
    }

    pub(super) async fn pair(
        &self,
        socket: &mut PhoneRelaySocket,
        key: &KeyPair,
        pairing: &DesktopPairing,
    ) -> Result<(Peer, PhoneChannel), LinkFault> {
        let input = PairInput {
            protocol: &self.protocol,
            static_key: key,
            pairing: pairing.pairing(),
            now: now_ms(),
            options: SessionOptions::default(),
            versions: None,
        };
        tokio::time::timeout(self.handshake_timeout, pair_phone(socket, input))
            .await
            .map_err(|_late| LinkFault::Handshake)?
            .map_err(|error| link_fault(&error))
    }

    pub(super) async fn reconnect(
        &self,
        socket: &mut PhoneRelaySocket,
        kept: &KeptDesktop,
        peer: &mut Option<Peer>,
    ) -> Result<PhoneChannel, RemoteError> {
        let request = PhoneReconnect {
            protocol: &self.protocol,
            static_key: &kept.phone_key,
            desktop_key: kept.desktop_key,
            versions: None,
            options: SessionOptions::default(),
            now: now_ms(),
        };
        tokio::time::timeout(
            self.handshake_timeout,
            reconnect_phone(socket, request, peer),
        )
        .await
        .unwrap_or_else(|_late| Err(RemoteError::handshake("the desktop did not answer")))
    }
}
