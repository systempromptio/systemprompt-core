//! The A2A leg presents a session the server issued: the bearer and the
//! request context carry the session id the sealed session issuer returned,
//! one session is held per user and reused while the issuer attests it
//! active, a revoked one is replaced, and a host whose issuer cannot issue
//! sends nothing.

use base64::Engine as _;
use systemprompt_agent_entry::messaging::invoker::invoke_error;
use systemprompt_identifiers::{SessionId, SessionSource};
use systemprompt_traits::AgentInvokeError;

use crate::messaging_rig::{RecordingIssuer, Rig, reply, rig, turn, user};

fn bearer_session(bearer: &str) -> Option<String> {
    let payload = bearer.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    claims["session_id"].as_str().map(ToOwned::to_owned)
}

fn sent_sessions(rig: &Rig) -> Vec<SessionId> {
    let sent = rig.dispatch.sent.lock().expect("sent");
    sent.iter().map(|s| s.session_id.clone()).collect()
}

#[tokio::test]
async fn a_turn_presents_the_session_the_issuer_issued() {
    let rig = rig(RecordingIssuer::default(), Ok(reply()));
    let alice = user("alice");
    turn(&rig.leg, &alice).await.expect("the turn is answered");

    assert_eq!(
        rig.issuer.issued(),
        vec![(alice.id.clone(), SessionSource::Api)]
    );
    let sent = rig.dispatch.sent.lock().expect("sent");
    let session = sent[0].session_id.clone();
    assert!(rig.issuer.active.lock().expect("active").contains(&session));
    assert_eq!(
        bearer_session(&sent[0].bearer).as_deref(),
        Some(session.as_str())
    );
}

#[tokio::test]
async fn a_second_turn_reuses_the_session_while_it_is_active() {
    let rig = rig(RecordingIssuer::default(), Ok(reply()));
    let alice = user("alice");
    turn(&rig.leg, &alice).await.expect("first turn");
    turn(&rig.leg, &alice).await.expect("second turn");

    assert_eq!(rig.issuer.issued().len(), 1);
    let sessions = sent_sessions(&rig);
    assert_eq!(sessions[0], sessions[1]);
}

#[tokio::test]
async fn a_revoked_session_is_replaced_by_a_fresh_one() {
    let rig = rig(RecordingIssuer::default(), Ok(reply()));
    let alice = user("alice");
    turn(&rig.leg, &alice).await.expect("first turn");
    rig.issuer.revoke(&sent_sessions(&rig)[0]);
    turn(&rig.leg, &alice).await.expect("second turn");

    assert_eq!(rig.issuer.issued().len(), 2);
    let sessions = sent_sessions(&rig);
    assert_ne!(sessions[0], sessions[1]);
}

#[tokio::test]
async fn each_user_holds_a_session_of_their_own() {
    let rig = rig(RecordingIssuer::default(), Ok(reply()));
    turn(&rig.leg, &user("alice")).await.expect("alice");
    turn(&rig.leg, &user("bob")).await.expect("bob");

    assert_eq!(rig.issuer.issued().len(), 2);
    let sessions = sent_sessions(&rig);
    assert_ne!(sessions[0], sessions[1]);
}

#[tokio::test]
async fn a_host_whose_issuer_cannot_issue_sends_nothing_and_reads_unavailable() {
    let refusing = RecordingIssuer {
        refuse: true,
        ..RecordingIssuer::default()
    };
    let rig = rig(refusing, Ok(reply()));
    let error = turn(&rig.leg, &user("alice"))
        .await
        .expect_err("no session can be issued");

    assert!(rig.dispatch.sent.lock().expect("sent").is_empty());
    assert!(matches!(invoke_error(error), AgentInvokeError::Unavailable));
}
