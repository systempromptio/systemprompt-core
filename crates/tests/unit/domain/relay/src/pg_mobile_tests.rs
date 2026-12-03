use chrono::{Duration, Utc};
use systemprompt_identifiers::UserId;
use systemprompt_relay::PgRelayStore;
use systemprompt_relay::credential::{
    AuthorizationCode, ConsentRequest, CredentialHash, MobileCredential,
};
use systemprompt_relay::ids::{MobileGrantId, RelayDeviceId};
use systemprompt_relay::store::{
    CodeRedemption, DecisionOutcome, GrantDecision, GrantOutcome, MobileAuthStore, NewGrant,
    RedeemOutcome, RelayStore,
};

use crate::pg_support::{person, store};
use crate::support::peer;

fn challenge(fill: char) -> String {
    std::iter::repeat_n(fill, 43).collect()
}

async fn approved(
    store: &PgRelayStore,
    user: &UserId,
    fill: char,
    ttl: Duration,
) -> CredentialHash {
    let now = Utc::now();
    let (_, request) = ConsentRequest::mint();
    let grant = NewGrant {
        id: MobileGrantId::generate(),
        user: user.clone(),
        request: request.clone(),
        challenge: challenge(fill),
        state: "opaque-state".to_owned(),
        device_name: "Pixel".to_owned(),
        now,
        expires_at: now + Duration::minutes(10),
        max_open: 10,
    };
    assert_eq!(
        store.insert_grant(&grant).await.unwrap(),
        GrantOutcome::Inserted
    );
    let (_, code) = AuthorizationCode::mint();
    let decision = GrantDecision {
        request,
        user: user.clone(),
        code: Some((code.clone(), now + ttl)),
        now,
    };
    assert_eq!(
        store.decide_grant(&decision).await.unwrap(),
        DecisionOutcome::Approved {
            state: "opaque-state".to_owned()
        }
    );
    assert_eq!(
        store.decide_grant(&decision).await.unwrap(),
        DecisionOutcome::Decided
    );
    code
}

fn redemption(code: &CredentialHash, fill: char, byte: u8) -> CodeRedemption {
    CodeRedemption {
        code: code.clone(),
        challenge: challenge(fill),
        device: RelayDeviceId::generate(),
        peer: peer(byte),
        credential: MobileCredential::mint().1,
        now: Utc::now(),
        max_devices: 5,
    }
}

#[tokio::test]
async fn a_code_signs_one_phone_in_and_its_replay_revokes_that_phone() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let code = approved(&store, &alice, 'a', Duration::minutes(10)).await;
    let first = redemption(&code, 'a', 20);
    let RedeemOutcome::SignedIn { device, replaced } = store.redeem_code(&first).await.unwrap()
    else {
        panic!("the code signs the phone in");
    };
    assert_eq!((device.user.clone(), replaced), (alice.clone(), None));
    assert!(
        store
            .find_phone_by_credential(&first.credential)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        store
            .redeem_code(&redemption(&code, 'a', 21))
            .await
            .unwrap(),
        RedeemOutcome::Used {
            user: alice.clone(),
            revoked: Some(device.id)
        }
    );
    assert!(store.list_devices(&alice).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_wrong_verifier_or_a_late_code_signs_nobody_in() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let code = approved(&store, &alice, 'b', Duration::minutes(10)).await;
    assert_eq!(
        store
            .redeem_code(&redemption(&code, 'c', 22))
            .await
            .unwrap(),
        RedeemOutcome::Mismatch
    );
    let late = approved(&store, &alice, 'd', Duration::seconds(-1)).await;
    assert_eq!(
        store
            .redeem_code(&redemption(&late, 'd', 23))
            .await
            .unwrap(),
        RedeemOutcome::Expired
    );
    let (_, never) = AuthorizationCode::mint();
    assert_eq!(
        store
            .redeem_code(&redemption(&never, 'd', 24))
            .await
            .unwrap(),
        RedeemOutcome::Unknown
    );
    assert!(store.list_devices(&alice).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_second_sign_in_from_the_same_peer_replaces_the_first() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let first_code = approved(&store, &alice, 'e', Duration::minutes(10)).await;
    let RedeemOutcome::SignedIn { device: first, .. } = store
        .redeem_code(&redemption(&first_code, 'e', 25))
        .await
        .unwrap()
    else {
        panic!("signs in");
    };
    let second_code = approved(&store, &alice, 'f', Duration::minutes(10)).await;
    let RedeemOutcome::SignedIn { replaced, .. } = store
        .redeem_code(&redemption(&second_code, 'f', 25))
        .await
        .unwrap()
    else {
        panic!("signs in again");
    };
    assert_eq!(replaced, Some(first.id));
    assert_eq!(store.list_devices(&alice).await.unwrap().len(), 1);
}

#[tokio::test]
async fn open_consents_are_capped_and_a_decision_is_bound_to_its_person() {
    let Some((pool, store)) = store().await else {
        // skip-ok: no DATABASE_URL; pg_support printed why the suite did not run.
        return;
    };
    let alice = person(&pool).await;
    let mallory = person(&pool).await;
    let now = Utc::now();
    let (_, request) = ConsentRequest::mint();
    let grant = |request: CredentialHash, max_open: u32| NewGrant {
        id: MobileGrantId::generate(),
        user: alice.clone(),
        request,
        challenge: challenge('g'),
        state: "s".to_owned(),
        device_name: "Phone".to_owned(),
        now,
        expires_at: now + Duration::minutes(10),
        max_open,
    };
    assert_eq!(
        store
            .insert_grant(&grant(request.clone(), 1))
            .await
            .unwrap(),
        GrantOutcome::Inserted
    );
    assert_eq!(
        store
            .insert_grant(&grant(ConsentRequest::mint().1, 1))
            .await
            .unwrap(),
        GrantOutcome::TooMany
    );
    let forged = GrantDecision {
        request: request.clone(),
        user: mallory,
        code: Some((AuthorizationCode::mint().1, now)),
        now,
    };
    assert_eq!(
        store.decide_grant(&forged).await.unwrap(),
        DecisionOutcome::Unknown
    );
    let denied = GrantDecision {
        request,
        user: alice.clone(),
        code: None,
        now,
    };
    assert_eq!(
        store.decide_grant(&denied).await.unwrap(),
        DecisionOutcome::Denied {
            state: "s".to_owned()
        }
    );
    let stale = NewGrant {
        expires_at: now - Duration::hours(2),
        ..grant(ConsentRequest::mint().1, 10)
    };
    assert_eq!(
        store.insert_grant(&stale).await.unwrap(),
        GrantOutcome::Inserted
    );
    assert!(
        store
            .delete_expired_grants(now - Duration::hours(1))
            .await
            .unwrap()
            >= 1
    );
}
