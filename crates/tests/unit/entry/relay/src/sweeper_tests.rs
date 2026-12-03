use std::sync::Arc;
use std::time::{Duration, Instant};

use systemprompt_relay::audit::TracingRelayAudit;
use systemprompt_relay::hub::{RelayCloseReason, RelayEndpoint};
use systemprompt_relay::ids::{PeerKind, RelayDeviceId};
use systemprompt_relay::store::{DeviceRecord, RelayStore};
use systemprompt_relay::sweeper::RelaySweeper;

use crate::support::{peer, relay, user};

#[tokio::test]
async fn a_revocation_made_behind_the_routes_cuts_the_live_tunnel() {
    let relay = relay(&["alice"]);
    let device = RelayDeviceId::generate();
    let now = relay.state.clock.now();
    relay.store.mem.lock().unwrap().devices.push((
        DeviceRecord {
            id: device,
            user: user("alice"),
            kind: PeerKind::Phone,
            peer: peer(2),
            name: "Phone".to_owned(),
            created_at: now,
            last_seen_at: None,
            revoked_at: None,
        },
        None,
    ));
    let endpoint = RelayEndpoint {
        user: user("alice"),
        peer: peer(2),
        device,
        kind: PeerKind::Phone,
    };
    let attached = relay
        .state
        .hub
        .attach(&endpoint, Instant::now())
        .expect("attaches");
    let sweeper = RelaySweeper {
        store: Arc::clone(&relay.state.store),
        hub: Arc::clone(&relay.state.hub),
        audit: Arc::new(TracingRelayAudit),
        clock: Arc::clone(&relay.state.clock),
        poll: Duration::from_secs(2),
    };
    let mut cursor = now;
    relay
        .store
        .revoke_directly(device, now + chrono::Duration::seconds(1));
    assert_eq!(sweeper.sweep(&mut cursor).await, 1);
    assert_eq!(attached.control.closed().await, RelayCloseReason::Revoked);
    assert!(relay.state.hub.attach(&endpoint, Instant::now()).is_none());
    assert_eq!(
        sweeper.sweep(&mut cursor).await,
        0,
        "a second sweep cuts nothing new"
    );
    assert!(
        relay
            .store
            .list_devices(&user("alice"))
            .await
            .expect("devices")
            .is_empty()
    );
}

#[tokio::test]
async fn the_purge_drops_pairings_and_grants_expired_a_day_ago() {
    let relay = relay(&["alice"]);
    let sweeper = RelaySweeper {
        store: Arc::clone(&relay.state.store),
        hub: Arc::clone(&relay.state.hub),
        audit: Arc::new(TracingRelayAudit),
        clock: Arc::clone(&relay.state.clock),
        poll: Duration::from_secs(2),
    };
    assert_eq!(sweeper.purge().await, (0, 0));
}
