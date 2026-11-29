//! The approval queue: listed, decided once, and the recorded outcome.

use std::sync::Arc;

use systemprompt_harness::client::approvals::Recording;
use systemprompt_mobile::{ApprovalsListener, ApprovalsSnapshot, FeaturePhase};
use systemprompt_models::sessions::{ApprovalDecision, ApprovalOutcome};
use systemprompt_scripted_instance::{ApprovalScript, ScriptedInstance};

use crate::fixture::{Seen, approval, signed_in};

impl ApprovalsListener for Seen<ApprovalsSnapshot> {
    fn changed(&self, state: ApprovalsSnapshot) {
        self.push(state);
    }
}

#[tokio::test]
async fn an_approval_is_listed_and_decided_once() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let approvals = phone.app.approvals().unwrap();
    let seen: Arc<Seen<ApprovalsSnapshot>> = Seen::new();
    let _watch = approvals.watch(Arc::clone(&seen) as _).await.unwrap();

    approvals.refresh().await.unwrap();
    let listed = approvals.state();
    let (first, second) = tokio::join!(
        approvals.decide(view.call_id.clone(), ApprovalDecision::Allow),
        approvals.decide(view.call_id.clone(), ApprovalDecision::Allow)
    );
    first.unwrap();
    second.unwrap();

    assert_eq!(listed.phase, FeaturePhase::Content);
    assert_eq!(listed.pending, vec![view.clone()]);
    let decided = approvals.state();
    assert!(decided.pending.is_empty());
    assert_eq!(decided.decided.len(), 1);
    assert_eq!(decided.decided[0].recording, Recording::Recorded);
    assert_eq!(decided.decided[0].outcome, ApprovalOutcome::Allowed);
    assert_eq!(instance.decisions().len(), 1, "the decision is sent once");
    assert!(
        seen.all()
            .iter()
            .any(|state| state.phase == FeaturePhase::Waiting)
    );
}
