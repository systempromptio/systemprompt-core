use serde_json::json;
use systemprompt_engine::run::{Governor, Verdict};
use systemprompt_identifiers::engine::{IdClock, SessionId};
use systemprompt_models::bridge::hook_events::GovernAnswer;
use systemprompt_harness::client::screen::governance::Ruling;

use crate::governance::fake_api::Answer;
use crate::governance::support::{rig, tool};

fn deny(reason: &str) -> GovernAnswer {
    serde_json::from_value(json!({
        "hookSpecificOutput": {
            "permissionDecision": "deny",
            "permissionDecisionReason": reason
        }
    }))
    .unwrap()
}

#[tokio::test]
async fn each_verdict_is_kept_for_its_session_with_the_subject() {
    let rig = rig(true, 3_600);
    let clock = IdClock::new();
    let session = SessionId::mint(&clock);
    let other = SessionId::mint(&clock);
    rig.api.answer(Answer::Verdict(deny("No shell here")));
    let verdict = rig.governance.tool_before(&tool(&session)).await;
    assert!(matches!(verdict, Verdict::Deny { .. }));

    let kept = rig.governance.decisions(&session);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].tool, "bash");
    assert_eq!(kept[0].subject, "ls");
    assert_eq!(
        kept[0].ruling,
        Ruling::Deny {
            reason: "No shell here".to_owned()
        }
    );
    assert!(rig.governance.decisions(&other).is_empty());

    rig.governance.clear();
    assert!(rig.governance.decisions(&session).is_empty());
}

#[tokio::test]
async fn no_decision_is_kept_when_verdicts_are_off() {
    let rig = rig(true, 3_600);
    let session = SessionId::mint(&IdClock::new());
    rig.governance.set_verdicts_enabled(false);
    let _verdict = rig.governance.tool_before(&tool(&session)).await;
    assert!(rig.governance.decisions(&session).is_empty());
}
