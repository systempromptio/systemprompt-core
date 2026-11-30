//! The approval queue's faults as the app reads them: a refresh that fails
//! over shown data is `Stale` with its fault, a policy refusal of an allow
//! is its own fault, and an opened call survives a refresh until closed.

use systemprompt_mobile::{FeatureFault, FeaturePhase};
use systemprompt_models::sessions::{ApprovalDecision, ApprovalOutcome, ModeAvailability};
use systemprompt_scripted_instance::{ApprovalScript, ScriptedInstance};

use crate::fixture::{approval, signed_in};

#[tokio::test]
async fn a_failed_refresh_is_stale_with_a_network_fault() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = phone.app.approvals().unwrap();

    approvals.refresh().await.unwrap();
    instance.shutdown().await.unwrap();
    approvals.refresh().await.unwrap();
    approvals.tick().await.unwrap();

    let phase = approvals.state().phase;
    assert!(
        matches!(
            phase,
            FeaturePhase::Stale {
                fault: FeatureFault::Network { .. },
                ..
            }
        ),
        "{phase:?}"
    );
}

#[tokio::test]
async fn an_allow_refused_by_policy_is_its_own_fault() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::refused_by_policy(view.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = phone.app.approvals().unwrap();

    approvals.refresh().await.unwrap();
    approvals
        .decide(view.call_id.clone(), ApprovalDecision::Allow)
        .await
        .unwrap();

    let fault = approvals.state().decision_fault.unwrap();
    assert_eq!(fault.call_id, view.call_id);
    assert_eq!(fault.fault, FeatureFault::PolicyDenied);
}

#[tokio::test]
async fn an_opened_call_decided_elsewhere_survives_a_refresh_until_closed() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::DecidedElsewhere {
            view: view.clone(),
            outcome: ApprovalOutcome::Allowed,
            decided_by: None,
            decided_at: chrono::Utc::now(),
        })
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = phone.app.approvals().unwrap();

    approvals.open(view.call_id.clone()).await.unwrap();
    approvals.refresh().await.unwrap();
    let kept = approvals.state();
    approvals.release_opened().await.unwrap();
    approvals.refresh().await.unwrap();

    assert_eq!(kept.opened, Some(view.call_id.clone()));
    assert_eq!(kept.pending, vec![view]);
    assert_eq!(approvals.state().opened, None);
    assert!(approvals.state().pending.is_empty());
}

#[tokio::test]
async fn the_run_list_states_whether_a_remote_run_can_start() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let list = phone.app.runs().unwrap().list().unwrap();

    list.refresh().await.unwrap();

    assert_eq!(
        list.state().start_availability,
        Some(ModeAvailability::Available)
    );
}
