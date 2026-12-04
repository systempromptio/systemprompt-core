use chrono::{DateTime, TimeDelta, Utc};
use systemprompt_identifiers::engine::{CallId, IdClock, SessionId};
use systemprompt_models::session::governance::{
    DecisionRecord, LastDecision, PolicySource, RuleLayer, Ruling, session_governance,
};
use systemprompt_models::session::rules::{Action, Rule};
use systemprompt_models::session::time::Ago;

fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::<Utc>::UNIX_EPOCH + TimeDelta::seconds(seconds)
}

fn record(
    session: &SessionId,
    call: &str,
    tool: &str,
    ruling: Ruling,
    when: i64,
) -> DecisionRecord {
    DecisionRecord {
        session: session.clone(),
        call: CallId::try_new(call).unwrap(),
        tool: tool.to_owned(),
        subject: "ls".to_owned(),
        ruling,
        at: at(when),
    }
}

#[test]
fn applied_rules_keep_layer_order_and_source() {
    let session = SessionId::mint(&IdClock::new());
    let project = [Rule::new("shell", "git *", Action::Allow)];
    let user = [
        Rule::new("edit", "*", Action::Ask),
        Rule::new("fetch", "*", Action::Deny),
    ];
    let layers = [
        RuleLayer {
            source: PolicySource::Project,
            rules: &project,
        },
        RuleLayer {
            source: PolicySource::User,
            rules: &user,
        },
    ];
    let model = session_governance(&session, &layers, &[], at(0));
    let sources: Vec<_> = model.applied.iter().map(|a| a.source).collect();
    assert_eq!(
        sources,
        [
            PolicySource::Project,
            PolicySource::User,
            PolicySource::User
        ]
    );
    let ids: Vec<_> = model.applied.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["0.0", "1.0", "1.1"]);
    assert!(model.decisions.is_empty());
    assert_eq!(model.last, None);
}

#[test]
fn decisions_are_the_sessions_own_newest_first() {
    let clock = IdClock::new();
    let mine = SessionId::mint(&clock);
    let other = SessionId::mint(&clock);
    let log = [
        record(&mine, "call_1", "bash", Ruling::Allow, 0),
        record(&other, "call_2", "bash", Ruling::Allow, 10),
        record(
            &mine,
            "call_3",
            "fetch",
            Ruling::Deny {
                reason: "No web".to_owned(),
            },
            3_000,
        ),
    ];
    let model = session_governance(&mine, &[], &log, at(3_600));
    let ids: Vec<_> = model.decisions.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["call_3", "call_1"]);
    let denied = &model.decisions[0];
    assert_eq!(denied.rule, Rule::new("fetch", "ls", Action::Deny));
    assert_eq!(denied.source, PolicySource::Instance);
    assert_eq!(denied.reason.as_deref(), Some("No web"));
    assert_eq!(denied.ago, Ago::Minutes(10));
    assert_eq!(model.decisions[1].reason, None);
    assert_eq!(
        model.last,
        Some(LastDecision {
            action: Action::Deny,
            tool: "fetch".to_owned(),
            ago: Ago::Minutes(10),
        })
    );
}
