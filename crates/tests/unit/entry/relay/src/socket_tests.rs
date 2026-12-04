//! The tunnel loop over a real server: both ends dial, envelopes cross each
//! way opaque but for the stamped sender, presence reaches the desktop, the
//! limits close a socket with their codes, and a revoked or silent socket is
//! swept.

use std::sync::Arc;
use std::time::Duration;

use futures_util::SinkExt;
use systemprompt_relay::RelayLimits;
use systemprompt_relay::audit::TracingRelayAudit;
use systemprompt_relay::config::RelayRate;
use systemprompt_relay::envelope::HEADER_LEN;
use systemprompt_relay::hub::RelayCloseReason;
use systemprompt_relay::sweeper::RelaySweeper;
use systemprompt_remote_wire::relay::{Presence, PresenceEvent};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use crate::socket_support::{
    close_code, desktop, device, next_binary, paired_phone, send_binary, serve,
};
use crate::support::{peer, user};

fn envelope(to: u8, from: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![systemprompt_relay::envelope::VERSION];
    bytes.extend_from_slice(peer(to).as_bytes());
    bytes.extend_from_slice(peer(from).as_bytes());
    bytes.extend_from_slice(&7u32.to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}

#[tokio::test]
async fn an_envelope_crosses_each_way_with_the_sender_stamped_and_presence_reaches_the_desktop() {
    let served = serve(&["alice"], RelayLimits::default()).await;
    let credential = paired_phone(&served, "alice", peer(2)).await;
    let mut desk = desktop(&served, "alice", peer(1)).await;
    let mut phone = device(&served, &credential)
        .await
        .expect("the phone socket opens");

    let presence = Presence::decode(&next_binary(&mut desk).await).expect("a presence frame");
    assert_eq!(
        (presence.to, presence.phone, presence.event),
        (peer(1), peer(2), PresenceEvent::Connected)
    );

    send_binary(&mut phone, envelope(1, 9, b"opaque to the relay")).await;
    let received = next_binary(&mut desk).await;
    assert_eq!(
        received,
        envelope(1, 2, b"opaque to the relay"),
        "the sender is the phone's own peer"
    );

    send_binary(&mut desk, envelope(2, 1, b"the reply")).await;
    assert_eq!(next_binary(&mut phone).await, envelope(2, 1, b"the reply"));

    phone.close(None).await.expect("the phone hangs up");
    let gone = Presence::decode(&next_binary(&mut desk).await).expect("a presence frame");
    assert_eq!(gone.event, PresenceEvent::Disconnected);
}

#[tokio::test]
async fn an_envelope_over_the_size_limit_closes_the_socket() {
    let limits = RelayLimits {
        max_envelope: HEADER_LEN + 64,
        ..RelayLimits::default()
    };
    let served = serve(&["alice"], limits).await;
    let mut desk = desktop(&served, "alice", peer(1)).await;
    send_binary(&mut desk, envelope(2, 1, &[0; 100])).await;
    assert_eq!(
        close_code(&mut desk).await,
        RelayCloseReason::TooLarge.code()
    );
}

#[tokio::test]
async fn a_burst_over_the_rate_limit_closes_the_socket() {
    let limits = RelayLimits {
        rate: RelayRate {
            messages_per_second: 1.0,
            message_burst: 2.0,
            ..RelayRate::default()
        },
        ..RelayLimits::default()
    };
    let served = serve(&["alice"], limits).await;
    let mut desk = desktop(&served, "alice", peer(1)).await;
    for _ in 0..6 {
        if desk
            .send(Message::Binary(envelope(2, 1, b"x").into()))
            .await
            .is_err()
        {
            break;
        }
    }
    assert_eq!(
        close_code(&mut desk).await,
        RelayCloseReason::RateLimited.code()
    );
}

#[tokio::test]
async fn a_text_frame_closes_the_socket() {
    let served = serve(&["alice"], RelayLimits::default()).await;
    let mut desk = desktop(&served, "alice", peer(1)).await;
    desk.send(Message::Text("hello".into()))
        .await
        .expect("written");
    assert_eq!(
        close_code(&mut desk).await,
        RelayCloseReason::BinaryOnly.code()
    );
}

#[tokio::test]
async fn a_socket_that_stops_answering_is_closed_for_its_heartbeat() {
    let limits = RelayLimits {
        heartbeat_interval: Duration::from_millis(100),
        heartbeat_timeout: Duration::from_millis(300),
        ..RelayLimits::default()
    };
    let served = serve(&["alice"], limits).await;
    let mut desk = desktop(&served, "alice", peer(1)).await;
    // Why: tungstenite answers a ping only while the socket is read, so not
    // reading is a peer that has gone silent.
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(
        close_code(&mut desk).await,
        RelayCloseReason::Heartbeat.code()
    );
}

#[tokio::test]
async fn a_revoked_phone_is_swept_off_its_live_socket_and_refused_after() {
    let served = serve(&["alice"], RelayLimits::default()).await;
    let credential = paired_phone(&served, "alice", peer(2)).await;
    let mut phone = device(&served, &credential)
        .await
        .expect("the phone socket opens");
    let state = &served.relay.state;
    let mut cursor = state.clock.now();
    let devices = state
        .store
        .list_devices(&user("alice"))
        .await
        .expect("devices");
    let now = state.clock.now() + chrono::Duration::seconds(1);
    served.relay.store.revoke_directly(devices[0].id, now);
    let sweeper = RelaySweeper {
        store: Arc::clone(&state.store),
        hub: Arc::clone(&state.hub),
        audit: Arc::new(TracingRelayAudit),
        clock: Arc::clone(&state.clock),
        poll: Duration::from_secs(2),
    };
    assert_eq!(sweeper.sweep(&mut cursor).await, 1);
    assert_eq!(
        close_code(&mut phone).await,
        RelayCloseReason::Revoked.code()
    );
    let refused = device(&served, &credential).await;
    assert!(
        matches!(&refused, Err(WsError::Http(response)) if response.status() == 401),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_socket_without_a_credential_is_refused_before_the_upgrade() {
    let served = serve(&["alice"], RelayLimits::default()).await;
    let refused = device(&served, "sprd1_not-a-credential").await;
    assert!(
        matches!(&refused, Err(WsError::Http(response)) if response.status() == 401),
        "{refused:?}"
    );
}
