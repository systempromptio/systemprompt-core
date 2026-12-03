use chrono::{Duration, Utc};
use systemprompt_identifiers::UserId;
use systemprompt_relay::PgRelayStore;
use systemprompt_relay::credential::{DeviceCredential, PairingToken};
use systemprompt_relay::ids::{PairingId, PeerKind, RelayDeviceId};
use systemprompt_relay::store::{
    ClaimOutcome, DesktopRegistration, NewPairing, PairingOutcome, PhoneClaim, RegisterOutcome,
    RelayStore, RevokeOutcome,
};

use crate::pg_support::{person, store};
use crate::support::peer;

async fn pairing(store: &PgRelayStore, user: &UserId, ttl: Duration) -> String {
    let (token, hash) = PairingToken::mint();
    let now = Utc::now();
    let outcome = store
        .insert_pairing(
            &NewPairing {
                id: PairingId::generate(),
                user: user.clone(),
                token: hash,
                created_at: now,
                expires_at: now + ttl,
            },
            5,
        )
        .await
        .expect("insert a pairing");
    assert_eq!(outcome, PairingOutcome::Inserted);
    token.expose().to_owned()
}

fn phone_claim(token: &str, byte: u8, max_devices: u32) -> PhoneClaim {
    let (_, credential) = DeviceCredential::mint();
    PhoneClaim {
        token: systemprompt_relay::credential::CredentialHash::of_pairing_token(token)
            .expect("a pairing token"),
        device: RelayDeviceId::generate(),
        peer: peer(byte),
        name: "Phone".to_owned(),
        credential,
        now: Utc::now(),
        max_devices,
    }
}

#[tokio::test]
async fn a_desktop_registers_once_per_peer_and_its_peer_is_not_a_phones() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let registration = DesktopRegistration {
        user: alice.clone(),
        peer: peer(1),
        now: Utc::now(),
        max_devices: 3,
    };
    let RegisterOutcome::Registered(first) = store.register_desktop(&registration).await.unwrap()
    else {
        panic!("the first desktop registers");
    };
    let RegisterOutcome::Registered(again) = store.register_desktop(&registration).await.unwrap()
    else {
        panic!("the same peer registers again");
    };
    assert_eq!(first.id, again.id);
    assert_eq!(first.kind, PeerKind::Desktop);
    let token = pairing(&store, &alice, Duration::minutes(5)).await;
    let claim = phone_claim(&token, 2, 3);
    assert!(matches!(
        store.claim_pairing(&claim).await.unwrap(),
        ClaimOutcome::Claimed { .. }
    ));
    let taken = DesktopRegistration {
        peer: peer(2),
        ..registration
    };
    assert_eq!(
        store.register_desktop(&taken).await.unwrap(),
        RegisterOutcome::PeerTaken
    );
}

#[tokio::test]
async fn a_pairing_is_claimed_once_and_not_after_it_expires() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let token = pairing(&store, &alice, Duration::minutes(5)).await;
    let ClaimOutcome::Claimed { device, .. } = store
        .claim_pairing(&phone_claim(&token, 3, 3))
        .await
        .unwrap()
    else {
        panic!("the claim succeeds");
    };
    assert_eq!(device.user, alice);
    assert_eq!(
        store
            .claim_pairing(&phone_claim(&token, 4, 3))
            .await
            .unwrap(),
        ClaimOutcome::Used
    );
    let stale = pairing(&store, &alice, Duration::seconds(-1)).await;
    assert_eq!(
        store
            .claim_pairing(&phone_claim(&stale, 5, 3))
            .await
            .unwrap(),
        ClaimOutcome::Expired
    );
    let (never_stored, _) = PairingToken::mint();
    assert_eq!(
        store
            .claim_pairing(&phone_claim(never_stored.expose(), 6, 3))
            .await
            .unwrap(),
        ClaimOutcome::Unknown
    );
}

#[tokio::test]
async fn the_owner_lock_holds_the_device_limit_against_concurrent_claims() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let first = pairing(&store, &alice, Duration::minutes(5)).await;
    let second = pairing(&store, &alice, Duration::minutes(5)).await;
    let (first, second) = (phone_claim(&first, 7, 1), phone_claim(&second, 8, 1));
    let (one, two) = tokio::join!(store.claim_pairing(&first), store.claim_pairing(&second));
    let outcomes = [one.unwrap(), two.unwrap()];
    let claimed = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, ClaimOutcome::Claimed { .. }))
        .count();
    let limited = outcomes
        .iter()
        .filter(|outcome| **outcome == ClaimOutcome::DeviceLimit)
        .count();
    assert_eq!((claimed, limited), (1, 1), "{outcomes:?}");
    assert_eq!(store.list_devices(&alice).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_phone_is_found_by_its_credential_until_it_is_revoked() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let bob = person(&pool).await;
    let token = pairing(&store, &alice, Duration::minutes(5)).await;
    let claim = phone_claim(&token, 9, 3);
    let ClaimOutcome::Claimed { device, .. } = store.claim_pairing(&claim).await.unwrap() else {
        panic!("the claim succeeds");
    };
    let found = store
        .find_phone_by_credential(&claim.credential)
        .await
        .unwrap()
        .expect("the phone is found");
    assert_eq!(found.id, device.id);
    let later = Utc::now() + Duration::seconds(5);
    store.touch_device(device.id, later).await.unwrap();
    let listed = store.list_devices(&alice).await.unwrap();
    assert_eq!(
        listed[0].last_seen_at.map(|at| at.timestamp()),
        Some(later.timestamp())
    );
    assert_eq!(
        store
            .revoke_device(&bob, device.id, Utc::now())
            .await
            .unwrap(),
        RevokeOutcome::NotFound,
        "another person cannot revoke it"
    );
    let since = Utc::now() - Duration::seconds(1);
    assert_eq!(
        store
            .revoke_device(&alice, device.id, Utc::now())
            .await
            .unwrap(),
        RevokeOutcome::Revoked
    );
    assert!(
        store
            .find_phone_by_credential(&claim.credential)
            .await
            .unwrap()
            .is_none()
    );
    let revoked = store.list_revoked_since(since).await.unwrap();
    assert!(
        revoked
            .iter()
            .any(|row| row.device == device.id && row.user == alice)
    );
    assert!(store.list_devices(&alice).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_desktop_is_not_revoked_from_the_devices_list() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let RegisterOutcome::Registered(desktop) = store
        .register_desktop(&DesktopRegistration {
            user: alice.clone(),
            peer: peer(10),
            now: Utc::now(),
            max_devices: 3,
        })
        .await
        .unwrap()
    else {
        panic!("registers");
    };
    assert_eq!(
        store
            .revoke_device(&alice, desktop.id, Utc::now())
            .await
            .unwrap(),
        RevokeOutcome::Desktop
    );
}

#[tokio::test]
async fn too_many_open_pairings_are_refused_and_expired_ones_are_purged() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let now = Utc::now();
    let make = |offset: i64| NewPairing {
        id: PairingId::generate(),
        user: alice.clone(),
        token: PairingToken::mint().1,
        created_at: now,
        expires_at: now + Duration::seconds(offset),
    };
    assert_eq!(
        store.insert_pairing(&make(60), 1).await.unwrap(),
        PairingOutcome::Inserted
    );
    assert_eq!(
        store.insert_pairing(&make(60), 1).await.unwrap(),
        PairingOutcome::TooMany
    );
    assert_eq!(store.count_open_pairings(&alice, now).await.unwrap(), 1);
    assert_eq!(
        store.insert_pairing(&make(-7_200), 5).await.unwrap(),
        PairingOutcome::Inserted
    );
    assert!(
        store
            .delete_expired_pairings(now - Duration::hours(1))
            .await
            .unwrap()
            >= 1
    );
}
