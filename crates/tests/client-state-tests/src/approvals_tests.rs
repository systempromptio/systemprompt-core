//! Scenarios 11 to 14: an approval allowed, denied with feedback, decided
//! elsewhere first, and timed out.

use chrono::{TimeDelta, Utc};
use systemprompt_harness::client::approvals::{
    Approvals, ApprovalsAction, ApprovalsState, Recording,
};
use systemprompt_harness::client::core::Phase;
use systemprompt_models::sessions::{ApprovalDecision, ApprovalOutcome};
use systemprompt_scripted_instance::{ApprovalScript, Route, ScriptedInstance};

use crate::fixture::{Recorder, approval, requests_on, signed_in};

#[tokio::test]
async fn scenario_11_an_approval_is_listed_and_allowed_once() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();
    let recorder = Recorder::of(approvals.cell());

    approvals.act(ApprovalsAction::Refresh).await;
    let decide = || ApprovalsAction::Decide {
        call_id: view.call_id.clone(),
        decision: ApprovalDecision::Allow,
    };
    tokio::join!(approvals.act(decide()), approvals.act(decide()));
    approvals.act(decide()).await;

    recorder.assert_passes(&[
        ("loading", &|s: &ApprovalsState| s.phase == Phase::Loading),
        ("pending", &|s| {
            s.phase == Phase::Content && s.pending == vec![view.clone()]
        }),
        ("waiting", &|s| {
            s.phase == Phase::Waiting && s.deciding == vec![view.call_id.clone()]
        }),
        ("recorded", &|s| {
            s.decided.len() == 1 && s.pending.is_empty()
        }),
    ]);
    let state = approvals.state();
    assert_eq!(state.decided[0].recording, Recording::Recorded);
    assert_eq!(state.decided[0].outcome, ApprovalOutcome::Allowed);
    assert_eq!(instance.decisions().len(), 1, "the decision is sent once");
    assert_eq!(
        requests_on(&instance, Route::Approvals)
            .iter()
            .filter(|record| record.method == "POST")
            .count(),
        1
    );
}

#[tokio::test]
async fn scenario_12_a_denial_carries_its_feedback_to_the_instance() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();
    let deny = ApprovalDecision::Deny {
        feedback: Some("Not that file".to_owned()),
    };

    approvals.act(ApprovalsAction::Refresh).await;
    approvals
        .act(ApprovalsAction::Decide {
            call_id: view.call_id.clone(),
            decision: deny.clone(),
        })
        .await;

    assert_eq!(instance.decisions()[0].decision, deny);
    assert_eq!(
        approvals.state().decided[0].outcome,
        ApprovalOutcome::Denied {
            feedback: Some("Not that file".to_owned())
        }
    );
}

#[tokio::test]
async fn scenario_13_a_decision_made_elsewhere_shows_the_recorded_outcome() {
    let view = approval(30);
    let decided_at = Utc::now() - TimeDelta::minutes(1);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::DecidedElsewhere {
            view: view.clone(),
            outcome: ApprovalOutcome::Allowed,
            decided_by: None,
            decided_at,
        })
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();

    approvals
        .act(ApprovalsAction::Open(view.call_id.clone()))
        .await;
    approvals
        .act(ApprovalsAction::Decide {
            call_id: view.call_id.clone(),
            decision: ApprovalDecision::Deny { feedback: None },
        })
        .await;
    approvals.act(ApprovalsAction::Refresh).await;

    let state = approvals.state();
    assert_eq!(state.decided.len(), 1);
    assert_eq!(state.decided[0].recording, Recording::DecidedElsewhere);
    assert_eq!(
        state.decided[0].outcome,
        ApprovalOutcome::Allowed,
        "the recorded outcome, not the phone's"
    );
    assert_eq!(state.decided[0].decided_at, decided_at);
    assert!(state.pending.is_empty());
}

#[tokio::test]
async fn scenario_14_an_approval_that_times_out_shows_as_timed_out() {
    let expiring = approval(2);
    let expired = approval(-1);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(expiring.clone()))
        .approval(ApprovalScript::pending(expired.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();

    phone.fakes.clock.advance(TimeDelta::minutes(-2));
    approvals
        .act(ApprovalsAction::Open(expired.call_id.clone()))
        .await;
    approvals
        .act(ApprovalsAction::Decide {
            call_id: expired.call_id.clone(),
            decision: ApprovalDecision::Allow,
        })
        .await;
    approvals.act(ApprovalsAction::Refresh).await;
    let listed = approvals.state();
    phone.fakes.clock.advance(TimeDelta::minutes(5));
    approvals.act(ApprovalsAction::Tick).await;

    let state = approvals.state();
    let outcome_of = |call_id| {
        state
            .decided
            .iter()
            .find(|done| &done.call_id == call_id)
            .map(|done| (done.recording, done.outcome.clone()))
    };
    assert!(
        listed
            .pending
            .iter()
            .any(|view| view.call_id == expiring.call_id)
    );
    assert_eq!(
        outcome_of(&expiring.call_id),
        Some((Recording::TimedOut, ApprovalOutcome::TimedOut))
    );
    assert_eq!(
        outcome_of(&expired.call_id),
        Some((Recording::Expired, ApprovalOutcome::TimedOut))
    );
    assert!(state.pending.is_empty());
}
