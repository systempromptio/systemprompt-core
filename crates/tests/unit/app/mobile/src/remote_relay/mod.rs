//! Remote control over the relay link for real: the phone pairs with a
//! scripted desktop through an in-memory relay, lists its sessions, sends every
//! action, resumes after the relay closes the socket, and reads a revoked
//! device, a forgotten phone and a refused claim.

mod desktop;
mod unpair;
mod vault;
mod web;

use std::sync::Arc;
use std::time::Duration;

use systemprompt_identifiers::engine::{PermissionId, QuestionId, SessionId};
use systemprompt_mobile::{
    DesktopVault, LinkFault, MemoryDesktopVault, PairedReply, PairingRejection, RelayDesktopLink,
    RemoteControl, RemoteFault, RemotePhase, RemoteRefusal, RemoteRequest, read_desktop_pairing,
};
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::pairing::{Pairing, PairingRequest};

use self::desktop::{SESSION, ScriptedDesktop, ScriptedRelay, now_ms, protocol};

const QUESTION: &str = "qst_001a1986eff6b02459a95c30ff";
const PERMISSION: &str = "per_001a1986eff6b02459a95c30ff";

struct Rig {
    desktop: Arc<ScriptedDesktop>,
    vault: Arc<MemoryDesktopVault>,
    remote: Arc<RemoteControl>,
}

fn rig() -> Rig {
    let key = KeyPair::generate().expect("a key");
    let pairing = Pairing::create(PairingRequest {
        instance: "https://demo.example".to_owned(),
        desktop_key: key.public,
        now: now_ms(),
        ttl_ms: 60_000,
        relay: Some(format!("sprp1_{}", "A".repeat(43))),
    })
    .expect("a pairing");
    let desktop = ScriptedDesktop::new(key, pairing);
    let vault = Arc::new(MemoryDesktopVault::default());
    let link = RelayDesktopLink::new(
        Arc::new(ScriptedRelay(Arc::clone(&desktop))),
        vault.clone(),
        protocol(),
    )
    .with_handshake_timeout(Duration::from_secs(5));
    let remote = RemoteControl::new(Arc::new(link), false);
    Rig {
        desktop,
        vault,
        remote,
    }
}

async fn paired(rig: &Rig) {
    let code = rig.desktop.pairing.encode(&protocol());
    let pairing = read_desktop_pairing(&code, &protocol(), i64::try_from(now_ms()).expect("fits"))
        .expect("reads");
    rig.remote
        .pair(pairing, "Pixel".to_owned())
        .await
        .expect("pairs");
    eventually(|| rig.remote.state().sessions.len() == 1).await;
}

async fn eventually(check: impl Fn() -> bool) {
    for _ in 0..500 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the condition never held");
}

fn session_id() -> SessionId {
    SessionId::parse(SESSION).expect("a session id")
}

#[tokio::test]
async fn a_paired_phone_lists_the_desktop_sessions_and_sends_every_action() {
    let rig = rig();
    paired(&rig).await;
    let state = rig.remote.state();
    assert_eq!(state.phase, RemotePhase::Connected);
    assert_eq!(state.desktop, "Studio Mac");
    assert_eq!(state.sessions[0].title, "Hello");
    let claims = rig.desktop.with(|desk| desk.claims.clone());
    assert_eq!(claims.len(), 1);
    assert_eq!(claims[0].name, "Pixel");
    let kept = rig.vault.open().expect("opens").expect("kept");
    assert_eq!(kept.desktop_key, rig.desktop.key.public);
    assert_eq!(kept.phone_key.public.peer_id(), claims[0].peer_id);
    assert_eq!(kept.credential, "sprd1_scripted");

    let remote = &rig.remote;
    remote.open(session_id()).await.expect("opens");
    remote
        .prompt(session_id(), "Summarise".to_owned())
        .await
        .expect("prompts");
    let question = QuestionId::parse(QUESTION).expect("an id");
    remote
        .answer(question.clone(), vec![vec!["Yes".to_owned()]])
        .await
        .expect("answers");
    remote.dismiss(question.clone()).await.expect("dismisses");
    let permission = PermissionId::parse(PERMISSION).expect("an id");
    remote
        .decide(permission.clone(), PairedReply::Once)
        .await
        .expect("decides");
    remote.stop(session_id()).await.expect("stops");
    let requests = rig.desktop.with(|desk| desk.requests.clone());
    assert_eq!(
        requests,
        vec![
            RemoteRequest::Sync,
            RemoteRequest::Open {
                session_id: session_id()
            },
            RemoteRequest::Prompt {
                session_id: session_id(),
                text: "Summarise".to_owned()
            },
            RemoteRequest::Answer {
                question_id: question.clone(),
                answers: vec![vec!["Yes".to_owned()]]
            },
            RemoteRequest::Dismiss {
                question_id: question
            },
            RemoteRequest::Decide {
                permission_id: permission,
                reply: PairedReply::Once
            },
            RemoteRequest::Stop {
                session_id: session_id()
            },
        ]
    );
}

#[tokio::test]
async fn a_refused_request_comes_back_with_the_desktops_reason() {
    let rig = rig();
    paired(&rig).await;
    rig.desktop
        .with(|desk| desk.refuse = Some(RemoteRefusal::Busy));
    assert_eq!(
        rig.remote.stop(session_id()).await,
        Err(RemoteFault::Refused {
            reason: RemoteRefusal::Busy
        })
    );
}

#[tokio::test]
async fn a_lifetime_close_redials_at_once_and_resumes_the_session() {
    let rig = rig();
    paired(&rig).await;
    let first = rig.desktop.with(|desk| desk.sessions[0].clone());
    rig.desktop.close(4000);
    eventually(|| rig.desktop.with(|desk| desk.resumes.len() == 1)).await;
    eventually(|| rig.remote.state().phase == RemotePhase::Connected).await;
    assert_eq!(rig.desktop.with(|desk| desk.resumes.clone()), vec![true]);
    assert_eq!(rig.desktop.with(|desk| desk.sessions[1].clone()), first);
    rig.remote
        .open(session_id())
        .await
        .expect("opens after the resume");
    assert!(
        rig.desktop
            .with(|desk| desk.requests.contains(&RemoteRequest::Open {
                session_id: session_id()
            }))
    );
}

#[tokio::test]
async fn a_revoked_close_forgets_the_desktop() {
    let rig = rig();
    paired(&rig).await;
    rig.desktop.close(4003);
    eventually(|| rig.remote.state().phase == RemotePhase::Revoked).await;
    assert!(rig.vault.open().expect("opens").is_none());
    assert_eq!(
        rig.remote.open(session_id()).await,
        Err(RemoteFault::NotPaired)
    );
}

#[tokio::test]
async fn a_desktop_that_forgot_the_phone_reads_as_a_changed_key() {
    let rig = rig();
    paired(&rig).await;
    rig.desktop.with(|desk| desk.knows_phone = false);
    rig.desktop.close(1012);
    eventually(|| rig.remote.state().phase == RemotePhase::KeyChanged).await;
    assert_eq!(
        rig.remote.open(session_id()).await,
        Err(RemoteFault::NotPaired)
    );
}

#[tokio::test]
async fn a_used_pairing_token_is_named() {
    let rig = rig();
    rig.desktop.with(|desk| {
        desk.claim_refusal = Some(LinkFault::PairingRejected {
            rejection: PairingRejection::Used,
        });
    });
    let code = rig.desktop.pairing.encode(&protocol());
    let pairing = read_desktop_pairing(&code, &protocol(), i64::try_from(now_ms()).expect("fits"))
        .expect("reads");
    let fault = LinkFault::PairingRejected {
        rejection: PairingRejection::Used,
    };
    assert_eq!(
        rig.remote.pair(pairing, "Pixel".to_owned()).await,
        Err(RemoteFault::Link { fault })
    );
    assert_eq!(rig.remote.state().phase, RemotePhase::Refused { fault });
    assert!(rig.vault.open().expect("opens").is_none());
}

#[tokio::test]
async fn unpair_closes_the_session_and_forgets_the_desktop() {
    let rig = rig();
    paired(&rig).await;
    rig.remote.unpair().await.expect("unpairs");
    eventually(|| rig.desktop.with(|desk| desk.closed.is_some())).await;
    assert!(
        rig.desktop
            .with(|desk| desk.closed.clone())
            .expect("closed")
            .contains("unpaired")
    );
    assert!(rig.vault.open().expect("opens").is_none());
    let state = rig.remote.state();
    assert_eq!(state.phase, RemotePhase::Unpaired);
    assert!(state.sessions.is_empty());
}
