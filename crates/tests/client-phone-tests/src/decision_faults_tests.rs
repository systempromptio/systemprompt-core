//! A decision that fails: an allow the instance's policy refuses is
//! `PhoneError::PolicyDenied` (a deny is still recorded), and a decision
//! whose connection breaks mid-answer is a transport fault.

use systemprompt_client::PhoneError;
use systemprompt_models::sessions::{ApprovalDecision, DecisionRecording};
use systemprompt_scripted_instance::{ApprovalScript, ScriptedInstance};

use crate::fixture::{approval, sign_in};

#[tokio::test]
async fn an_allow_refused_by_policy_is_policy_denied_and_a_deny_is_recorded() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::refused_by_policy(view.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let listed = client.pending_approvals().await.unwrap();
    let allow = client
        .decide_approval(&view.call_id, ApprovalDecision::Allow)
        .await;
    let for_session = client
        .decide_approval(&view.call_id, ApprovalDecision::AllowForSession)
        .await;
    let deny = client
        .decide_approval(&view.call_id, ApprovalDecision::Deny { feedback: None })
        .await
        .unwrap();

    assert_eq!(listed.approvals, vec![view]);
    assert!(matches!(allow, Err(PhoneError::PolicyDenied)), "{allow:?}");
    assert!(
        matches!(for_session, Err(PhoneError::PolicyDenied)),
        "{for_session:?}"
    );
    assert_eq!(deny.recording, DecisionRecording::Recorded);
    assert_eq!(
        instance.decisions().len(),
        3,
        "every decision sent is recorded"
    );
}

#[tokio::test]
async fn a_decision_whose_connection_drops_is_a_transport_fault() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::decision_drops(view.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let answer = client
        .decide_approval(&view.call_id, ApprovalDecision::Allow)
        .await;

    assert!(
        matches!(answer, Err(PhoneError::Transport { .. })),
        "{answer:?}"
    );
    assert!(answer.unwrap_err().is_transient());
}
