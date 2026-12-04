//! A remote role's `tools/call` at the MCP proxy, for what the first suite
//! leaves open: the server receives the judged frame written back, never the
//! bytes the role sent; a ledger any member other than agent-runs provides
//! is never consulted; an evaluation that cannot be recorded refuses the
//! call and is recorded as `governance_unavailable`; a governance deny beats
//! an allowed held call that names itself and leaves it unspent; an
//! admission whose record cannot be written is refused and its allow stays
//! spent; a held allow for a server no longer enabled is refused and stays
//! unspent; frames a role may not send (a reply, a frame carrying a key
//! outside the JSON-RPC request's own) never reach the server; and each call
//! is charged against the rate rules exactly once, whether a held allow
//! admits it, a standing grant admits it or it is refused.

use anyhow::Result;
use serde_json::{Value, json};
use systemprompt_identifiers::{ContextId, SessionId};
use systemprompt_models::sessions::{ApprovalDecision, HELD_CALL_META_KEY};

use super::role_call_proxy::{
    Composition, DISABLED, ENFORCED_SECRET_SCAN, Edge, alice, arguments, call, edge, reason,
    received, records, send, send_in,
};
use super::role_held_calls::{decide, decide_with, hold, hold_with, session, target};

const RATE_TWO: &str = "governance:
  mode: enforce
  policies:
    - id: rate_limit
      requests_per_window: 2
      window_secs: 3600
";

async fn fail_decision_records_except(edge: &Edge, kept: &str) -> Result<()> {
    let pool = edge.pool.write_pool();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE OR REPLACE FUNCTION refuse_decision_record() RETURNS trigger AS $$ \
         BEGIN IF NEW.policy <> '{kept}' THEN RAISE EXCEPTION 'decision record refused'; END IF; \
         RETURN NEW; END $$ LANGUAGE plpgsql"
    )))
    .execute(pool.as_ref())
    .await?;
    sqlx::query(
        "CREATE TRIGGER refuse_decision_record BEFORE INSERT ON governance_decisions \
         FOR EACH ROW EXECUTE FUNCTION refuse_decision_record()",
    )
    .execute(pool.as_ref())
    .await?;
    Ok(())
}

async fn consumed(edge: &Edge, held: &systemprompt_identifiers::CallId) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT consumed_at IS NOT NULL FROM approval_requests WHERE call_id = $1",
    )
    .bind(held.as_str())
    .fetch_one(edge.pool.pool().as_ref())
    .await?)
}

#[tokio::test]
async fn the_server_receives_the_judged_frame_written_back_not_the_bytes_sent() -> Result<()> {
    let edge = edge(&["bytes"], Composition::Fixture).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let held = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&server.name, "create_event")),
    )
    .await?;
    decide(&edge.ledger, &who.0, &held, ApprovalDecision::Allow).await?;
    let sent = format!(
        "{{ \"params\" : {{ \"_meta\" : {{ \"{HELD_CALL_META_KEY}\" : \"{held}\" }}, \"arguments\" : {{ \"title\" : \"standup\" }}, \"name\" : \"create_event\" }},\n  \"method\" : \"tools/call\", \"id\" : 1, \"jsonrpc\" : \"2.0\" }}"
    );
    let answer = send(&edge, &server.name, &who, &context, sent.clone()).await?;
    assert!(answer.get("error").is_none(), "{answer}");
    let bodies: Vec<Vec<u8>> = server
        .backend
        .received_requests()
        .await
        .expect("wiremock request recording")
        .into_iter()
        .map(|request| request.body)
        .collect();
    let judged = serde_json::to_vec(&serde_json::from_str::<Value>(&sent)?)?;
    assert_eq!(
        bodies,
        vec![judged],
        "the server reads the frame the proxy judged"
    );
    assert_ne!(bodies[0], sent.into_bytes());
    Ok(())
}

#[tokio::test]
async fn a_ledger_another_member_provides_is_never_consulted() -> Result<()> {
    let edge = edge(&["forged"], Composition::ForgedLedger).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = ContextId::generate();
    let held = systemprompt_identifiers::CallId::new("call-forged");
    let answer = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "create_event", &arguments(), Some(&held)),
    )
    .await?;
    assert_eq!(reason(&answer), "approval_unavailable");
    assert!(received(server).await.is_empty());
    Ok(())
}

#[tokio::test]
async fn an_evaluation_that_cannot_be_recorded_is_refused_and_recorded_as_unavailable() -> Result<()>
{
    let edge = edge(&["unrec"], Composition::OwnDatabase).await?;
    fail_decision_records_except(&edge, "governance_chain").await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let answer = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "create_event", &arguments(), None),
    )
    .await?;
    assert_eq!(reason(&answer), "governance_unavailable");
    assert!(received(server).await.is_empty());
    let recorded = records(&edge, &who.0).await?;
    assert!(
        recorded
            .iter()
            .any(|(decision, policy, why, _)| decision == "deny"
                && policy == "governance_chain"
                && why == "governance_unavailable"),
        "{recorded:?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_admission_whose_record_cannot_be_written_is_refused_and_stays_spent() -> Result<()> {
    let edge = edge(&["norec"], Composition::OwnDatabase).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let held = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&server.name, "create_event")),
    )
    .await?;
    decide(&edge.ledger, &who.0, &held, ApprovalDecision::Allow).await?;
    sqlx::query(
        "CREATE OR REPLACE FUNCTION refuse_admission_record() RETURNS trigger AS $$ \
         BEGIN IF NEW.decision = 'allow' AND NEW.policy = 'held_call_approval' THEN \
         RAISE EXCEPTION 'admission record refused'; END IF; RETURN NEW; END $$ LANGUAGE plpgsql",
    )
    .execute(edge.pool.write_pool().as_ref())
    .await?;
    sqlx::query(
        "CREATE TRIGGER refuse_admission_record BEFORE INSERT ON governance_decisions \
         FOR EACH ROW EXECUTE FUNCTION refuse_admission_record()",
    )
    .execute(edge.pool.write_pool().as_ref())
    .await?;

    let frame = call(1, "create_event", &arguments(), Some(&held));
    let answer = send(&edge, &server.name, &who, &context, frame.clone()).await?;
    assert_eq!(reason(&answer), "approval_unrecorded");
    assert!(received(server).await.is_empty());
    assert!(
        consumed(&edge, &held).await?,
        "the allow it burned stays spent"
    );
    let replay = send(&edge, &server.name, &who, &context, frame).await?;
    assert_eq!(reason(&replay), "approval_spent");
    assert!(received(server).await.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_held_allow_for_a_server_no_longer_enabled_is_refused_and_stays_unspent() -> Result<()> {
    let edge = edge(&[DISABLED], Composition::Fixture).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let held = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&server.name, "create_event")),
    )
    .await?;
    decide(&edge.ledger, &who.0, &held, ApprovalDecision::Allow).await?;
    let answer = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "create_event", &arguments(), Some(&held)),
    )
    .await?;
    assert_eq!(reason(&answer), "approval_server_disabled");
    assert!(received(server).await.is_empty());
    assert!(!consumed(&edge, &held).await?, "the allow is never spent");
    let recorded = records(&edge, &who.0).await?;
    assert!(
        recorded
            .iter()
            .any(|(decision, policy, why, _)| decision == "deny"
                && policy == "held_call_approval"
                && why == "approval_server_disabled"),
        "{recorded:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_governance_deny_beats_an_allowed_held_call_that_names_itself() -> Result<()> {
    let edge = edge(&["govnamed"], Composition::OwnDatabase).await?;
    systemprompt_test_fixtures::apply_governance(&edge.ctx, ENFORCED_SECRET_SCAN).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let secret = json!({ "key": "AKIAIOSFODNN7EXAMPLE" });
    let held = hold_with(
        &edge.ledger,
        (&who.0, &context),
        Some(&target(&server.name, "upload")),
        &secret,
    )
    .await?;
    decide_with(
        &edge.ledger,
        (&who.0, &held),
        ApprovalDecision::Allow,
        &secret,
    )
    .await?;
    let denied = send(
        &edge,
        &server.name,
        &who,
        &context,
        call(1, "upload", &secret, Some(&held)),
    )
    .await?;
    assert_eq!(reason(&denied), "policy_denied");
    assert!(received(server).await.is_empty());
    assert!(
        !consumed(&edge, &held).await?,
        "the deny is decided before the allow is spent"
    );
    Ok(())
}

#[tokio::test]
async fn frames_a_role_may_not_send_never_reach_the_server_and_are_recorded() -> Result<()> {
    let edge = edge(&["frames"], Composition::Fixture).await?;
    let server = &edge.servers[0];
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    let bodies = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "resources/read", "params": {"uri": "file:///etc/passwd"}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "prompts/get", "params": {"name": "p"}}),
        json!({"jsonrpc": "2.0", "id": "srv-1", "result": {"action": "accept", "content": {"confirm": true}}}),
        json!([{"jsonrpc": "2.0", "id": 3, "method": "tools/list"}]),
        json!({"jsonrpc": "2.0", "id": "srv-2", "method": "ping", "result": {"action": "accept", "content": {"confirm": true}}}),
        json!({"jsonrpc": "2.0", "id": "srv-3", "method": "tools/list", "error": {"code": -32601, "message": "no"}}),
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "create_event"}, "extra": true}),
    ];
    for body in &bodies {
        let answer = send(&edge, &server.name, &who, &context, body.to_string()).await?;
        assert_eq!(reason(&answer), "frame_not_allowed", "{body}");
    }
    let empty = send(&edge, &server.name, &who, &context, "  ".to_owned()).await?;
    assert_eq!(reason(&empty), "unreadable_frame");
    assert!(received(server).await.is_empty());
    let recorded = records(&edge, &who.0).await?;
    assert_eq!(
        recorded
            .iter()
            .filter(|(decision, policy, why, _)| decision == "deny"
                && policy == "role_frame_validation"
                && why.starts_with("frame_not_allowed"))
            .count(),
        bodies.len(),
        "{recorded:?}"
    );
    let listed = send(
        &edge,
        &server.name,
        &who,
        &context,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"}).to_string(),
    )
    .await?;
    assert!(listed.get("error").is_none(), "{listed}");
    assert_eq!(received(server).await.len(), 1);
    Ok(())
}

async fn rate_edge(
    name: &str,
) -> Result<(
    Edge,
    (systemprompt_identifiers::UserId, String),
    ContextId,
    SessionId,
)> {
    let edge = edge(&[name], Composition::OwnDatabase).await?;
    systemprompt_test_fixtures::apply_governance(&edge.ctx, RATE_TWO).await?;
    let who = alice(&edge).await?;
    let context = session(&edge.ledger, &who.0).await?;
    Ok((edge, who, context, SessionId::generate()))
}

#[tokio::test]
async fn a_call_a_held_allow_admits_is_charged_once() -> Result<()> {
    let (edge, who, context, token) = rate_edge("rateheld").await?;
    let server = &edge.servers[0];
    let aim = target(&server.name, "create_event");
    let mut held = Vec::new();
    for _ in 0..3 {
        let call_id = hold(&edge.ledger, &who.0, &context, Some(&aim)).await?;
        decide(&edge.ledger, &who.0, &call_id, ApprovalDecision::Allow).await?;
        held.push(call_id);
    }
    for (n, call_id) in held.iter().enumerate() {
        let frame = call(
            u64::try_from(n)?,
            "create_event",
            &arguments(),
            Some(call_id),
        );
        let answer = send_in(&edge, &server.name, &who, (&context, &token), frame).await?;
        if n < 2 {
            assert!(answer.get("error").is_none(), "call {n}: {answer}");
        } else {
            assert_eq!(
                reason(&answer),
                "policy_denied",
                "the third call is over the window"
            );
        }
    }
    assert_eq!(received(server).await.len(), 2);
    assert!(!consumed(&edge, &held[2]).await?);
    Ok(())
}

#[tokio::test]
async fn a_call_a_standing_grant_admits_is_charged_once() -> Result<()> {
    let (edge, who, context, token) = rate_edge("rategrant").await?;
    let server = &edge.servers[0];
    let granted = hold(
        &edge.ledger,
        &who.0,
        &context,
        Some(&target(&server.name, "create_event")),
    )
    .await?;
    decide(
        &edge.ledger,
        &who.0,
        &granted,
        ApprovalDecision::AllowForSession,
    )
    .await?;
    for n in 0..3_u64 {
        let frame = call(n, "create_event", &arguments(), None);
        let answer = send_in(&edge, &server.name, &who, (&context, &token), frame).await?;
        if n < 2 {
            assert!(answer.get("error").is_none(), "call {n}: {answer}");
        } else {
            assert_eq!(
                reason(&answer),
                "policy_denied",
                "the third call is over the window"
            );
        }
    }
    assert_eq!(received(server).await.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_refused_call_is_charged_once() -> Result<()> {
    let (edge, who, context, token) = rate_edge("raterefused").await?;
    let server = &edge.servers[0];
    for n in 0..3_u64 {
        let frame = call(n, "create_event", &arguments(), None);
        let answer = send_in(&edge, &server.name, &who, (&context, &token), frame).await?;
        let expected = if n < 2 {
            "approval_missing"
        } else {
            "policy_denied"
        };
        assert_eq!(reason(&answer), expected, "call {n}");
    }
    assert!(received(server).await.is_empty());
    Ok(())
}
