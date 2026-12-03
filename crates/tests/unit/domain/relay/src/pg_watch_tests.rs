use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use systemprompt_relay::audit::TracingRelayAudit;
use systemprompt_relay::clock::RelaySystemClock;
use systemprompt_relay::credential::{DeviceCredential, PairingToken};
use systemprompt_relay::hub::{RelayCloseReason, RelayEndpoint};
use systemprompt_relay::ids::{PairingId, PeerKind, RelayDeviceId};
use systemprompt_relay::repository::{listen_hints, publish_hint};
use systemprompt_relay::store::{ClaimOutcome, NewPairing, PhoneClaim, RelayStore};
use systemprompt_relay::sweeper::RelaySweeper;
use systemprompt_relay::{RelayHub, RelayLimits};
use tokio_util::sync::CancellationToken;

use crate::pg_support::{person, store};
use crate::support::peer;

fn hub() -> Arc<RelayHub> {
    let limits = RelayLimits::default();
    Arc::new(RelayHub::new(limits.ring, limits.outbound_queue))
}

#[tokio::test]
async fn a_notify_reaches_the_persons_desktop_through_the_listener() {
    let Some((pool, _store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let hub = hub();
    let desktop = RelayEndpoint {
        user: alice.clone(),
        peer: peer(30),
        device: RelayDeviceId::generate(),
        kind: PeerKind::Desktop,
    };
    let mut attached = hub.attach(&desktop, Instant::now()).expect("attaches");
    let token = CancellationToken::new();
    let listener = tokio::spawn(listen_hints(
        Arc::clone(&hub),
        Arc::clone(&pool),
        token.clone(),
    ));
    let delivered = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            publish_hint(&pool, &alice, None, "drive")
                .await
                .expect("notify");
            if let Ok(Some(frame)) =
                tokio::time::timeout(Duration::from_millis(250), attached.rx.recv()).await
            {
                return frame;
            }
        }
    })
    .await
    .expect("the hint arrives");
    assert!(
        String::from_utf8_lossy(&delivered).contains("drive.changed"),
        "{delivered:?}"
    );
    token.cancel();
    listener.await.expect("the listener stops on cancel");
}

#[tokio::test]
async fn the_sweeper_cuts_a_tunnel_revoked_in_the_database() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let now = Utc::now();
    let (token, hash) = PairingToken::mint();
    store
        .insert_pairing(
            &NewPairing {
                id: PairingId::generate(),
                user: alice.clone(),
                token: hash,
                created_at: now,
                expires_at: now + chrono::Duration::minutes(5),
            },
            5,
        )
        .await
        .unwrap();
    let ClaimOutcome::Claimed { device, .. } = store
        .claim_pairing(&PhoneClaim {
            token: systemprompt_relay::credential::CredentialHash::of_pairing_token(token.expose())
                .expect("a token"),
            device: RelayDeviceId::generate(),
            peer: peer(31),
            name: "Phone".to_owned(),
            credential: DeviceCredential::mint().1,
            now,
            max_devices: 5,
        })
        .await
        .unwrap()
    else {
        panic!("claimed");
    };
    let hub = hub();
    let endpoint = RelayEndpoint {
        user: alice.clone(),
        peer: device.peer,
        device: device.id,
        kind: PeerKind::Phone,
    };
    let attached = hub.attach(&endpoint, Instant::now()).expect("attaches");
    let shared: Arc<dyn RelayStore> = Arc::new(store.clone());
    let sweeper = RelaySweeper {
        store: shared,
        hub: Arc::clone(&hub),
        audit: Arc::new(TracingRelayAudit),
        clock: Arc::new(RelaySystemClock),
        poll: Duration::from_secs(2),
    };
    let mut cursor = Utc::now() - chrono::Duration::seconds(1);
    store
        .revoke_device(&alice, device.id, Utc::now())
        .await
        .unwrap();
    assert_eq!(sweeper.sweep(&mut cursor).await, 1);
    assert_eq!(attached.control.closed().await, RelayCloseReason::Revoked);
}
