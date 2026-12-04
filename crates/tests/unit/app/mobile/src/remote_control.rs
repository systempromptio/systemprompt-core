//! Remote control from the phone over a fake link: reading the desktop's
//! pairing code, the connection's phases and backoff, and every action the
//! phone sends a paired desktop.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use systemprompt_identifiers::engine::{PermissionId, QuestionId, SessionId};
use systemprompt_mobile::{
    DesktopLink, DesktopPairing, LinkEvent, LinkFault, LinkFuture, PairedEvent, PairedReply,
    PairingRefusal, RemoteAnswer, RemoteConnection, RemoteControl, RemoteFault, RemotePhase,
    RemoteRefusal, RemoteRequest, RemoteSignal, read_desktop_pairing,
};
use systemprompt_remote::RemoteProtocol;

const NOW: i64 = 1_793_558_773_000;
const SCHEME: &str = "fixture://pair#";

fn protocol() -> RemoteProtocol {
    RemoteProtocol::new(b"fixture-prologue".to_vec(), SCHEME)
}
const SESSION: &str = "ses_001a1986eff6b02459a95c30ff";

fn session_id() -> SessionId {
    SessionId::parse(SESSION).expect("a session id")
}

fn base64url(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |word, (at, byte)| {
            word | (u32::from(*byte) << (16 - 8 * at))
        });
        for at in 0..=chunk.len() {
            out.push(char::from(DIGITS[((word >> (18 - 6 * at)) & 63) as usize]));
        }
    }
    out
}

fn code(instance: &str, expires: i64, relay: Option<&str>) -> String {
    let mut payload = serde_json::json!({
        "v": 1,
        "instance": instance,
        "desktopKey": base64url(&[7; 32]),
        "token": base64url(&[9; 32]),
        "expires": expires,
    });
    if let Some(relay) = relay {
        payload["relay"] = relay.into();
    }
    format!("{SCHEME}{}", base64url(payload.to_string().as_bytes()))
}

fn relay_token() -> String {
    format!("sprp1_{}", "A".repeat(43))
}

#[test]
fn a_desktop_code_is_read_with_its_secrets_kept_in_rust() {
    let pairing = read_desktop_pairing(
        &format!(
            "  {}\n",
            code("https://demo.example", NOW + 60_000, Some(&relay_token()))
        ),
        &protocol(),
        NOW,
    )
    .expect("reads");
    assert_eq!(pairing.instance(), "https://demo.example");
    assert_eq!(pairing.expires_at_ms(), NOW + 60_000);
    assert!(pairing.claims_a_relay_device());
    assert_eq!(pairing.desktop_key(), &[7; 32]);
    assert_eq!(pairing.token(), &[9; 32]);
    assert!(!format!("{pairing:?}").contains("token"));
}

#[test]
fn a_bad_desktop_code_is_refused_before_dialing() {
    let refused = |text: &str| read_desktop_pairing(text, &protocol(), NOW).expect_err("refused");
    assert_eq!(refused("0a1b2c3d4e5f"), PairingRefusal::NotAPairingCode);
    assert!(matches!(
        refused(&format!("{SCHEME}***")),
        PairingRefusal::Malformed { .. }
    ));
    assert_eq!(
        refused(&code("https://demo.example", NOW - 1, None)),
        PairingRefusal::Expired
    );
    assert_eq!(
        refused(&code("http://demo.example", NOW + 1, None)),
        PairingRefusal::InstanceRefused
    );
    assert!(matches!(
        refused(&code("https://demo.example", NOW + 1, Some("sprp1_short"))),
        PairingRefusal::Malformed { .. }
    ));
    let loopback = read_desktop_pairing(
        &code("http://127.0.0.1:8080", NOW + 1, None),
        &protocol(),
        NOW,
    )
    .expect("loopback");
    assert!(!loopback.claims_a_relay_device());
    let newer = serde_json::json!({"v": 2, "instance": "https://a.example", "desktopKey": "", "token": "", "expires": NOW + 1});
    assert_eq!(
        refused(&format!(
            "{SCHEME}{}",
            base64url(newer.to_string().as_bytes())
        )),
        PairingRefusal::Incompatible { found: 2 }
    );
}

#[test]
fn closes_redial_now_back_off_or_revoke() {
    let mut connection = RemoteConnection::paired();
    assert_eq!(
        connection.step(RemoteSignal::Connected),
        &RemotePhase::Connected
    );
    assert_eq!(
        connection.step(RemoteSignal::Closed { code: 4000 }),
        &RemotePhase::Reconnecting {
            attempt: 1,
            retry_in_ms: 0
        }
    );
    assert_eq!(
        connection.step(RemoteSignal::Closed { code: 1006 }),
        &RemotePhase::Reconnecting {
            attempt: 2,
            retry_in_ms: 2_000
        }
    );
    for _ in 0..10 {
        connection.step(RemoteSignal::Failed {
            fault: LinkFault::Network,
        });
    }
    assert_eq!(connection.redial_in_ms(), Some(30_000));
    connection.step(RemoteSignal::Connected);
    assert_eq!(
        connection.step(RemoteSignal::Closed { code: 1008 }),
        &RemotePhase::Reconnecting {
            attempt: 1,
            retry_in_ms: 1_000
        }
    );
    assert_eq!(
        connection.step(RemoteSignal::Closed { code: 4003 }),
        &RemotePhase::Revoked
    );
    assert!(!connection.is_paired());
    assert_eq!(
        connection.step(RemoteSignal::Closed { code: 1006 }),
        &RemotePhase::Unpaired
    );
}

#[test]
fn a_refused_pairing_is_shown_not_retried() {
    let mut connection = RemoteConnection::default();
    connection.step(RemoteSignal::PairStarted);
    let fault = LinkFault::KeyMismatch;
    assert_eq!(
        connection.step(RemoteSignal::Failed { fault }),
        &RemotePhase::Refused { fault }
    );
    assert_eq!(connection.redial_in_ms(), None);
}

#[derive(Debug, Default)]
struct FakeLink {
    sent: Mutex<Vec<RemoteRequest>>,
    heard: Mutex<VecDeque<LinkEvent>>,
    refuse: Mutex<Option<RemoteRefusal>>,
    forgotten: Mutex<bool>,
    paired_with: Mutex<Option<String>>,
}

impl DesktopLink for FakeLink {
    fn pair(&self, pairing: &DesktopPairing, phone_name: &str) -> LinkFuture<'_, ()> {
        *self.paired_with.lock().expect("lock") =
            Some(format!("{} as {phone_name}", pairing.instance()));
        Box::pin(async { Ok(()) })
    }

    fn connect(&self) -> LinkFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn call(&self, request: RemoteRequest) -> LinkFuture<'_, RemoteAnswer> {
        self.sent.lock().expect("lock").push(request);
        let answer = self
            .refuse
            .lock()
            .expect("lock")
            .map_or(RemoteAnswer::Done, |reason| RemoteAnswer::Refused {
                reason,
            });
        Box::pin(async move { Ok(answer) })
    }

    fn next(&self) -> LinkFuture<'_, Option<LinkEvent>> {
        let event = self.heard.lock().expect("lock").pop_front();
        Box::pin(async move { Ok(event) })
    }

    fn forget(&self) -> LinkFuture<'_, ()> {
        *self.forgotten.lock().expect("lock") = true;
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn pairing_connects_syncs_and_every_action_reaches_the_desktop() {
    let link = Arc::new(FakeLink::default());
    let remote = RemoteControl::new(link.clone(), false);
    assert_eq!(remote.open(session_id()).await, Err(RemoteFault::NotPaired));
    let pairing = read_desktop_pairing(
        &code("https://demo.example", NOW + 60_000, Some(&relay_token())),
        &protocol(),
        NOW,
    )
    .expect("reads");
    remote
        .pair(pairing, "Pixel".to_owned())
        .await
        .expect("pairs");
    assert_eq!(remote.state().phase, RemotePhase::Connected);
    assert_eq!(
        link.paired_with.lock().expect("lock").as_deref(),
        Some("https://demo.example as Pixel")
    );
    remote.open(session_id()).await.expect("open");
    remote
        .prompt(session_id(), "Go on".to_owned())
        .await
        .expect("prompt");
    remote
        .answer(
            QuestionId::parse("qst_001a1986eff6b02459a95c30ff").expect("a question id"),
            vec![vec!["Yes".to_owned()]],
        )
        .await
        .expect("answer");
    remote
        .dismiss(QuestionId::parse("qst_001a1986eff6b02459a95c30ff").expect("a question id"))
        .await
        .expect("dismiss");
    remote
        .decide(
            PermissionId::parse("per_001a1986eff6b02459a95c30ff").expect("a permission id"),
            PairedReply::Once,
        )
        .await
        .expect("decide");
    remote.stop(session_id()).await.expect("stop");
    assert!(SessionId::parse("not-an-id").is_err());
    let ops: Vec<String> = link
        .sent
        .lock()
        .expect("lock")
        .iter()
        .map(|request| {
            serde_json::to_value(request).expect("serialises")["op"]
                .as_str()
                .expect("op")
                .to_owned()
        })
        .collect();
    assert_eq!(
        ops,
        [
            "sync", "open", "prompt", "answer", "dismiss", "decide", "stop"
        ]
    );
    *link.refuse.lock().expect("lock") = Some(RemoteRefusal::AlreadySettled);
    assert_eq!(
        remote.stop(session_id()).await,
        Err(RemoteFault::Refused {
            reason: RemoteRefusal::AlreadySettled
        })
    );
}

#[tokio::test]
async fn what_the_desktop_sends_fills_the_list_and_unpair_forgets_it() {
    let link = Arc::new(FakeLink::default());
    let remote = RemoteControl::new(link.clone(), true);
    let session = serde_json::json!({"type": "session_updated", "session": {
        "id": SESSION, "project_id": "prj_001a1986eff6b025afcefe594f", "parent_id": null, "directory": "/work/hello",
        "title": "Hello", "agent": null, "model": null, "permission": null, "revert": null,
        "summary": {"additions": 0, "deletions": 0, "files": 0}, "metadata": {},
        "created_at": NOW, "updated_at": NOW, "archived_at": null}});
    link.heard.lock().expect("lock").extend([
        LinkEvent::Model(Box::new(PairedEvent::DesktopNamed {
            name: "Studio Mac".to_owned(),
        })),
        LinkEvent::Model(Box::new(serde_json::from_value(session).expect("event"))),
        LinkEvent::Closed {
            code: 1012,
            reason: "shutdown".to_owned(),
        },
    ]);
    assert!(remote.pump().await);
    assert!(remote.pump().await);
    let state = remote.state();
    assert_eq!(state.desktop, "Studio Mac");
    assert_eq!(state.sessions.len(), 1);
    assert_eq!(state.sessions[0].project, "hello");
    assert!(remote.session(session_id()).is_some());
    assert!(remote.pump().await);
    assert_eq!(
        remote.state().phase,
        RemotePhase::Reconnecting {
            attempt: 1,
            retry_in_ms: 0
        }
    );
    assert!(!remote.pump().await);
    remote.unpair().await.expect("unpairs");
    assert!(*link.forgotten.lock().expect("lock"));
    assert_eq!(remote.state().phase, RemotePhase::Unpaired);
    assert!(remote.state().sessions.is_empty());
}
