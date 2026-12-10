//! Sessions, approvals, schedules and mode availability as a phone calls
//! them, against the scripted instance's in-memory stores.

use chrono::{TimeDelta, Utc};
use reqwest::{Method, StatusCode};
use systemprompt_identifiers::{MessageId, UserId};
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::AgUiEventBuilder;
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalDecisionRequest, ApprovalDecisionResponse, ApprovalOutcome,
    ClientControl, ClientSurface, ControlSendRequest, CreateScheduleRequest, DecisionRecording,
    ExecutionMode, InstanceModePolicy, ModeAvailability, ModeAvailabilityReport, ModeUnavailable,
    PendingApprovals, ScheduleCadence, SchedulePage, ScheduleState, ScheduleSummary, SessionPage,
    SessionState, SessionSummary, SetSchedulePausedRequest, StartRemoteSessionRequest,
    StartRemoteSessionResponse, TurnIndex, WorkspaceSource,
};
use systemprompt_scripted_instance::{ApprovalScript, Route, ScriptedInstance, SessionScript};

use crate::mobile_fixture::{Phone, agent, approval, read_summary, route, summary};

fn ids(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| line.strip_prefix("id:"))
        .map(|id| id.trim().parse().unwrap())
        .collect()
}

#[tokio::test]
async fn the_session_list_filters_by_state_and_mode_and_pages_newest_first() {
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Running,
            3,
        )))
        .session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Running,
            1,
        )))
        .session(SessionScript::new(summary(
            ExecutionMode::Sandboxed,
            SessionState::Running,
            2,
        )))
        .session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Completed,
            0,
        )))
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let first: SessionPage = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .query(&[("states", "running"), ("modes", "remote"), ("limit", "1")])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(first.sessions.len(), 1);
    assert_eq!(first.sessions[0].title, "remote session");
    let cursor = first.next_cursor.clone().unwrap();
    let second: SessionPage = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .query(&[
            ("states", "running"),
            ("modes", "remote"),
            ("cursor", cursor.as_str()),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(second.sessions.len(), 1);
    assert!(second.next_cursor.is_none());
    assert!(second.sessions[0].created_at < first.sessions[0].created_at);

    let refused = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .query(&[("states", "sleeping")])
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert!(
        instance
            .requests()
            .iter()
            .any(|record| record.route == Route::Sessions)
    );
    assert!(instance.unscripted_requests().is_empty());
}

#[tokio::test]
async fn a_dropped_stream_resumes_from_its_cursor_with_no_gap_and_no_duplicate() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 0);
    let context = held.context_id.as_str().to_owned();
    let script = (0..5)
        .fold(SessionScript::new(held.clone()), |script, step| {
            script.event(
                TurnIndex(0),
                AgUiEventBuilder::step_started(format!("step {step}")),
            )
        })
        .drop_after(2);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    assert_eq!(read_summary(&phone, &context).await, held);

    let stream = route(ApiPaths::SESSION_STREAM_ROUTE, "context_id", &context);
    let cut = phone
        .call(Method::GET, &stream)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(ids(&cut), [0, 1]);
    assert_eq!(
        instance.unconsumed_streams(),
        std::slice::from_ref(&context)
    );

    let resumed = phone
        .call(Method::GET, &stream)
        .header("last-event-id", "1")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(ids(&resumed), [2, 3, 4]);
    assert!(instance.unconsumed_streams().is_empty());
}

#[tokio::test]
async fn a_phone_starts_remote_sessions_only_and_control_takes_no_decision() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = Phone::sign_in(&instance).await;

    let report: ModeAvailabilityReport = phone
        .call(Method::GET, ApiPaths::SESSION_MODES)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(report.surface, ClientSurface::Phone);
    for offer in report.modes {
        assert_eq!(
            offer.availability.is_available(),
            offer.mode == ExecutionMode::Remote
        );
    }

    let started: StartRemoteSessionResponse = phone
        .call(Method::POST, ApiPaths::SESSIONS_REMOTE)
        .json(&StartRemoteSessionRequest {
            model: None,
            effort: None,
            approval: None,
            message_id: MessageId::generate(),
            agent: Some(agent()),
            resume_agent: None,
            prompt: "Tidy the docs".to_owned(),
            workspace: WorkspaceSource::None,
            context: Vec::new(),
            activate: Vec::new(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(started.mode, ExecutionMode::Remote);
    let context = started.context_id.as_str().to_owned();
    let control = route(ApiPaths::SESSION_CONTROL_ROUTE, "context_id", &context);

    let steer = ControlSendRequest {
        command: ClientControl::Steer {
            message_id: MessageId::generate(),
            text: "Only the README".to_owned(),
            context: Vec::new(),
            activate: Vec::new(),
            agent: None,
            resume_agent: None,
        },
    };
    let sent = phone
        .call(Method::POST, &control)
        .json(&steer)
        .send()
        .await
        .unwrap();
    assert_eq!(sent.status(), StatusCode::ACCEPTED);
    let approve = r#"{"command":{"kind":"approve","call_id":"call-1"}}"#;
    let refused = phone
        .call(Method::POST, &control)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(approve)
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let cancel = ControlSendRequest {
        command: ClientControl::Cancel,
    };
    phone
        .call(Method::POST, &control)
        .json(&cancel)
        .send()
        .await
        .unwrap();

    let read: SessionSummary = read_summary(&phone, &context).await;
    assert_eq!(read.state, SessionState::Cancelled);
    let commands: Vec<ClientControl> = instance.controls().into_iter().map(|c| c.command).collect();
    assert_eq!(commands, [steer.command, cancel.command]);
}

#[tokio::test]
async fn an_instance_policy_reports_remote_disabled_and_refuses_it() {
    let instance = ScriptedInstance::builder()
        .mode_policy(InstanceModePolicy::try_new([ExecutionMode::Unrestricted]).unwrap())
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let report: ModeAvailabilityReport = phone
        .call(Method::GET, ApiPaths::SESSION_MODES)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let remote = report
        .modes
        .iter()
        .find(|offer| offer.mode == ExecutionMode::Remote)
        .unwrap();
    assert_eq!(
        remote.availability,
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::DisabledByInstance
        }
    );
    let refused = phone
        .call(Method::POST, ApiPaths::SESSIONS_REMOTE)
        .json(&StartRemoteSessionRequest {
            model: None,
            effort: None,
            approval: None,
            message_id: MessageId::generate(),
            agent: Some(agent()),
            resume_agent: None,
            prompt: "x".to_owned(),
            workspace: WorkspaceSource::None,
            context: Vec::new(),
            activate: Vec::new(),
        })
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

async fn decide(
    phone: &Phone,
    call_id: &str,
    decision: ApprovalDecision,
) -> ApprovalDecisionResponse {
    phone
        .call(
            Method::POST,
            &route(ApiPaths::APPROVAL_DECISION_ROUTE, "call_id", call_id),
        )
        .json(&ApprovalDecisionRequest {
            decision,
            input_hash: None,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn approvals_record_the_first_decision_and_answer_later_ones_with_it() {
    let pending = approval(10);
    let denied = approval(10);
    let expired = approval(-1);
    let elsewhere = approval(10);
    let other = UserId::new("someone-else");
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(pending.clone()))
        .approval(ApprovalScript::pending(denied.clone()))
        .approval(ApprovalScript::pending(expired.clone()))
        .approval(ApprovalScript::DecidedElsewhere {
            view: elsewhere.clone(),
            outcome: ApprovalOutcome::Allowed,
            decided_by: Some(other.clone()),
            decided_at: Utc::now() - TimeDelta::seconds(5),
        })
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let listed: PendingApprovals = phone
        .call(Method::GET, ApiPaths::APPROVALS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut listed: Vec<_> = listed
        .approvals
        .into_iter()
        .map(|view| view.call_id)
        .collect();
    listed.sort();
    let mut wanted = vec![pending.call_id.clone(), denied.call_id.clone()];
    wanted.sort();
    assert_eq!(listed, wanted);

    let first = decide(&phone, pending.call_id.as_str(), ApprovalDecision::Allow).await;
    assert_eq!(first.recording, DecisionRecording::Recorded);
    assert_eq!(first.outcome, ApprovalOutcome::Allowed);
    let again = decide(
        &phone,
        pending.call_id.as_str(),
        ApprovalDecision::Deny { feedback: None },
    )
    .await;
    assert_eq!(again.recording, DecisionRecording::AlreadyDecided);
    assert_eq!(again.outcome, ApprovalOutcome::Allowed);

    let feedback = Some("Not that file".to_owned());
    let no = decide(
        &phone,
        denied.call_id.as_str(),
        ApprovalDecision::Deny {
            feedback: feedback.clone(),
        },
    )
    .await;
    assert_eq!(
        no.outcome,
        ApprovalOutcome::Denied {
            feedback: feedback.clone()
        }
    );

    let late = decide(&phone, expired.call_id.as_str(), ApprovalDecision::Allow).await;
    assert_eq!(late.recording, DecisionRecording::Expired);
    assert_eq!(late.outcome, ApprovalOutcome::TimedOut);

    let lost = decide(&phone, elsewhere.call_id.as_str(), ApprovalDecision::Allow).await;
    assert_eq!(lost.recording, DecisionRecording::AlreadyDecided);
    assert_eq!(lost.decided_by, Some(other));

    let recorded = instance.decisions();
    assert_eq!(recorded.len(), 5);
    assert!(recorded.iter().any(|d| d.call_id == denied.call_id
        && d.decision
            == ApprovalDecision::Deny {
                feedback: feedback.clone()
            }));
    assert!(
        instance
            .requests()
            .iter()
            .any(|record| record.route == Route::Approvals)
    );
}

#[tokio::test]
async fn a_schedule_is_created_paused_and_run_now_into_a_remote_session() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = Phone::sign_in(&instance).await;
    let created: ScheduleSummary = phone
        .call(Method::POST, ApiPaths::SESSION_SCHEDULES)
        .json(&CreateScheduleRequest {
            name: "Nightly triage".to_owned(),
            agent: agent(),
            prompt: "Triage new issues".to_owned(),
            workspace: WorkspaceSource::None,
            cadence: Some(ScheduleCadence {
                cron: "0 2 * * *".to_owned(),
                time_zone: None,
            }),
            model: None,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = created.id.as_str().to_owned();
    let listed: SchedulePage = phone
        .call(Method::GET, ApiPaths::SESSION_SCHEDULES)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed.schedules, std::slice::from_ref(&created));
    assert!(listed.next_cursor.is_none());

    let paused: ScheduleSummary = phone
        .call(
            Method::PUT,
            &route(ApiPaths::SESSION_SCHEDULE_PAUSE_ROUTE, "schedule_id", &id),
        )
        .json(&SetSchedulePausedRequest { paused: true })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(matches!(paused.state, ScheduleState::Paused { .. }));

    let fired: StartRemoteSessionResponse = phone
        .call(
            Method::POST,
            &route(ApiPaths::SESSION_SCHEDULE_RUN_ROUTE, "schedule_id", &id),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let page: SessionPage = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .query(&[("modes", "remote")])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        page.sessions
            .iter()
            .any(|s| s.context_id == fired.context_id)
    );
    assert!(instance.schedules()[0].last_fired_at.is_some());
    assert!(
        instance
            .requests()
            .iter()
            .any(|record| record.route == Route::Schedules)
    );
}
