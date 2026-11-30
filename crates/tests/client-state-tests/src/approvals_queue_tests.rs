//! The approval queue across refreshes: an opened call is kept until it is
//! closed, the recent list is newest first, a failed refresh over shown data
//! is `Stale` with its fault and stays so, and a decision fails with a
//! policy refusal or a transport fault.

use chrono::{TimeDelta, Utc};
use systemprompt_harness::client::approvals::{Approvals, ApprovalsAction, Recording};
use systemprompt_harness::client::core::{Fault, Phase};
use systemprompt_models::sessions::{ApprovalDecision, ApprovalOutcome};
use systemprompt_scripted_instance::{ApprovalScript, ScriptedInstance};

use crate::fixture::{approval, signed_in};

#[tokio::test]
async fn an_opened_call_the_list_does_not_hold_survives_a_refresh() {
    let listed = approval(30);
    let opened = approval(30);
    let decided_at = Utc::now() - TimeDelta::minutes(1);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(listed.clone()))
        .approval(ApprovalScript::DecidedElsewhere {
            view: opened.clone(),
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
        .act(ApprovalsAction::Open(opened.call_id.clone()))
        .await;
    approvals.act(ApprovalsAction::Refresh).await;
    let refreshed = approvals.state();
    approvals
        .act(ApprovalsAction::Decide {
            call_id: opened.call_id.clone(),
            decision: ApprovalDecision::Deny { feedback: None },
        })
        .await;
    approvals.act(ApprovalsAction::Refresh).await;
    let answered = approvals.state();
    approvals.act(ApprovalsAction::ReleaseOpened).await;
    approvals.act(ApprovalsAction::Refresh).await;

    assert_eq!(refreshed.opened, Some(opened.call_id.clone()));
    assert_eq!(refreshed.pending, vec![listed.clone(), opened.clone()]);
    assert_eq!(answered.decided.len(), 1);
    assert_eq!(answered.decided[0].recording, Recording::DecidedElsewhere);
    assert_eq!(answered.pending, vec![listed.clone()]);
    let closed = approvals.state();
    assert_eq!(closed.opened, None);
    assert_eq!(
        closed.decided.len(),
        1,
        "a decided call stays in the recent list"
    );
}

#[tokio::test]
async fn an_opened_call_that_expires_is_shown_timed_out_after_a_refresh() {
    let expiring = approval(2);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(expiring.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();

    approvals
        .act(ApprovalsAction::Open(expiring.call_id.clone()))
        .await;
    phone.fakes.clock.advance(TimeDelta::minutes(3));
    approvals.act(ApprovalsAction::Refresh).await;

    let state = approvals.state();
    assert!(state.pending.is_empty());
    assert_eq!(state.decided.len(), 1);
    assert_eq!(state.decided[0].recording, Recording::TimedOut);
}

#[tokio::test]
async fn decided_calls_stay_across_a_refresh_newest_first() {
    let first = approval(30);
    let second = approval(30);
    let waiting = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(first.clone()))
        .approval(ApprovalScript::pending(second.clone()))
        .approval(ApprovalScript::pending(waiting.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();

    approvals.act(ApprovalsAction::Refresh).await;
    for call_id in [&first.call_id, &second.call_id] {
        approvals
            .act(ApprovalsAction::Decide {
                call_id: call_id.clone(),
                decision: ApprovalDecision::Allow,
            })
            .await;
    }
    approvals.act(ApprovalsAction::Refresh).await;

    let state = approvals.state();
    assert_eq!(state.pending, vec![waiting]);
    let order: Vec<_> = state
        .decided
        .iter()
        .map(|done| done.call_id.clone())
        .collect();
    assert_eq!(order, vec![second.call_id, first.call_id]);
    assert!(
        state
            .decided
            .windows(2)
            .all(|pair| pair[0].decided_at >= pair[1].decided_at)
    );
}

#[tokio::test]
async fn a_failed_refresh_over_shown_data_is_stale_with_its_fault_and_stays_stale() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();

    approvals.act(ApprovalsAction::Refresh).await;
    let since = approvals.state().refreshed_at.unwrap();
    instance.shutdown().await.unwrap();
    let started = std::time::Instant::now();
    approvals.act(ApprovalsAction::Refresh).await;
    let elapsed = started.elapsed();
    let stale = approvals.state();
    approvals.act(ApprovalsAction::Tick).await;

    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "took {elapsed:?}"
    );
    assert!(
        matches!(
            stale.phase,
            Phase::Stale { since: at, fault: Fault::Network(_) } if at == since
        ),
        "{:?}",
        stale.phase
    );
    assert_eq!(stale.pending, vec![view]);
    assert_eq!(
        approvals.state().phase,
        stale.phase,
        "a tick keeps the queue stale"
    );
}

#[tokio::test]
async fn a_decision_refused_by_policy_or_dropped_reports_its_fault() {
    let refused = approval(30);
    let dropped = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::refused_by_policy(refused.clone()))
        .approval(ApprovalScript::decision_drops(dropped.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = Approvals::new(&phone.context).unwrap();
    let decide = |call_id: &systemprompt_identifiers::CallId| ApprovalsAction::Decide {
        call_id: call_id.clone(),
        decision: ApprovalDecision::Allow,
    };

    approvals.act(ApprovalsAction::Refresh).await;
    approvals.act(decide(&refused.call_id)).await;
    let by_policy = approvals.state();
    approvals.act(decide(&dropped.call_id)).await;
    let in_transport = approvals.state();

    assert_eq!(
        by_policy.decision_fault,
        Some((refused.call_id.clone(), Fault::PolicyDenied))
    );
    assert!(matches!(
        in_transport.decision_fault,
        Some((ref call_id, Fault::Network(_))) if *call_id == dropped.call_id
    ));
    assert_eq!(
        in_transport.pending.len(),
        2,
        "a failed decision leaves the call pending"
    );
    assert!(in_transport.decided.is_empty());
    assert_eq!(in_transport.phase, Phase::Content);
}
