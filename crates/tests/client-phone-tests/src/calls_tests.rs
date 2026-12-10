//! Agents, sessions, schedules, approvals and notifications through the
//! typed calls, and how a refusal maps to `PhoneError`.

use chrono::{TimeDelta, Utc};
use systemprompt_client::{PhoneError, Refusal};
use systemprompt_identifiers::{CallId, ContextId, MessageId, ScheduledJobId};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::AgUiEventBuilder;
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::notifications::{
    FeedQuery, MarkRead, MarkSeen, PushProvider, PushToken, RegisterPushTokenRequest,
};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ClientControl, ClientSurface, CreateScheduleRequest,
    DecisionRecording, ExecutionMode, InstanceModePolicy, ModeAvailability, ModeUnavailable,
    ScheduleCadence, ScheduleState, SessionListQuery, SessionOrigin, SessionProvenance,
    SessionState, StartRemoteSessionRequest, TurnIndex, WorkspaceSource,
};
use systemprompt_scripted_instance::{
    ApprovalScript, Route, ScriptedInstance, SessionScript, TestUser,
};

use crate::fixture::{agent, approval, notification, requests_on, sign_in, summary};

#[tokio::test]
async fn agents_are_listed_from_the_registry() {
    let card = AgentCard::builder(
        "scripted-agent".to_owned(),
        "An agent".to_owned(),
        "http://127.0.0.1/agent".to_owned(),
        "1.0.0".to_owned(),
    )
    .build();
    let instance = ScriptedInstance::builder()
        .agent(card)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let agents = client.list_agents().await.unwrap();

    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].name, "scripted-agent");
}

#[tokio::test]
async fn sessions_are_filtered_by_state_and_mode_and_paged_newest_first() {
    let newest = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let older = summary(ExecutionMode::Remote, SessionState::Running, 3);
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(older.clone()))
        .session(SessionScript::new(newest.clone()))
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
    let (client, _token) = sign_in(&instance).await;
    let mut query = SessionListQuery {
        states: vec![SessionState::Running],
        modes: vec![ExecutionMode::Remote],
        archived: false,
        cursor: None,
        limit: Some(1),
        schedule: None,
        origin: None,
    };

    let first = client.list_sessions(&query).await.unwrap();
    query.cursor.clone_from(&first.next_cursor);
    let second = client.list_sessions(&query).await.unwrap();

    assert_eq!(first.sessions, vec![newest]);
    assert!(first.next_cursor.is_some());
    assert_eq!(second.sessions, vec![older]);
    assert_eq!(second.next_cursor, None);
}

#[tokio::test]
async fn the_sessions_one_schedule_started_are_listed_alone() {
    let schedule = ScheduledJobId::generate();
    let fired = systemprompt_models::sessions::SessionSummary {
        provenance: SessionProvenance::Schedule {
            schedule_id: schedule.clone(),
        },
        ..summary(ExecutionMode::Remote, SessionState::Completed, 1)
    };
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(fired.clone()))
        .session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Completed,
            2,
        )))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let listed = client
        .list_sessions(&SessionListQuery {
            schedule: Some(schedule),
            ..SessionListQuery::default()
        })
        .await
        .unwrap();

    assert_eq!(listed.sessions, vec![fired]);
}

#[tokio::test]
async fn conversations_and_scheduled_runs_are_listed_apart() {
    let fired = systemprompt_models::sessions::SessionSummary {
        provenance: SessionProvenance::Schedule {
            schedule_id: ScheduledJobId::generate(),
        },
        ..summary(ExecutionMode::Remote, SessionState::Completed, 1)
    };
    let asked = summary(ExecutionMode::Remote, SessionState::Completed, 2);
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(fired.clone()))
        .session(SessionScript::new(asked.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let conversations = client
        .list_sessions(&SessionListQuery {
            origin: Some(SessionOrigin::Conversation),
            ..SessionListQuery::default()
        })
        .await
        .unwrap();
    let scheduled = client
        .list_sessions(&SessionListQuery {
            origin: Some(SessionOrigin::Schedule),
            ..SessionListQuery::default()
        })
        .await
        .unwrap();

    assert_eq!(conversations.sessions, vec![asked]);
    assert_eq!(scheduled.sessions, vec![fired]);
}

#[tokio::test]
async fn a_session_is_read_with_its_cursor_and_cancelled_through_control() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let context_id = held.context_id.clone();
    let script = SessionScript::new(held.clone())
        .event(TurnIndex(0), AgUiEventBuilder::step_started("plan"))
        .event(TurnIndex(0), AgUiEventBuilder::step_finished("plan"));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let detail = client.read_session(&context_id).await.unwrap();
    client
        .control_session(&context_id, ClientControl::Cancel)
        .await
        .unwrap();
    let after = client.read_session(&context_id).await.unwrap();

    assert_eq!(detail.summary, held);
    assert_eq!(detail.cursor.map(|cursor| cursor.0), Some(1));
    assert_eq!(after.summary.state, SessionState::Cancelled);
    let controls = instance.controls();
    assert_eq!(controls.len(), 1);
    assert_eq!(controls[0].command, ClientControl::Cancel);
}

#[tokio::test]
async fn a_remote_session_starts_and_a_phone_is_offered_only_remote() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (client, _token) = sign_in(&instance).await;

    let started = client
        .start_remote_session(&StartRemoteSessionRequest {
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
        .await
        .unwrap();
    let report = client.session_modes(ClientSurface::Phone).await.unwrap();
    let listed = client
        .list_sessions(&SessionListQuery::default())
        .await
        .unwrap();

    assert_eq!(started.mode, ExecutionMode::Remote);
    assert_eq!(listed.sessions[0].context_id, started.context_id);
    assert_eq!(report.surface, ClientSurface::Phone);
    for offer in report.modes {
        let expected = if offer.mode == ExecutionMode::Remote {
            ModeAvailability::Available
        } else {
            ModeAvailability::Unavailable {
                reason: ModeUnavailable::NotOnThisSurface,
            }
        };
        assert_eq!(offer.availability, expected, "{}", offer.mode);
    }
}

#[tokio::test]
async fn an_instance_that_forbids_remote_sessions_is_a_forbidden_error() {
    let instance = ScriptedInstance::builder()
        .mode_policy(InstanceModePolicy::try_new([ExecutionMode::Sandboxed]).unwrap())
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let refused = client
        .start_remote_session(&StartRemoteSessionRequest {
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
        .await
        .unwrap_err();

    assert!(matches!(
        refused,
        PhoneError::Forbidden(Refusal { status: 403, .. })
    ));
}

#[tokio::test]
async fn a_schedule_is_created_paused_resumed_and_run_now() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (client, _token) = sign_in(&instance).await;

    let created = client
        .create_schedule(&CreateScheduleRequest {
            name: "Nightly triage".to_owned(),
            agent: agent(),
            prompt: "Triage the inbox".to_owned(),
            workspace: WorkspaceSource::None,
            cadence: Some(ScheduleCadence {
                cron: "0 2 * * *".to_owned(),
                time_zone: None,
            }),
            model: None,
        })
        .await
        .unwrap();
    let listed = client.list_schedules().await.unwrap();
    let paused = client.pause_schedule(&created.id).await.unwrap();
    let resumed = client.resume_schedule(&created.id).await.unwrap();
    let fired = client.run_schedule_now(&created.id).await.unwrap();
    let read = client.read_schedule(&created.id).await.unwrap();
    let sessions = client
        .list_sessions(&SessionListQuery::default())
        .await
        .unwrap();

    assert_eq!(listed.schedules, vec![created.clone()]);
    assert!(matches!(paused.state, ScheduleState::Paused { .. }));
    assert_eq!(resumed.state, ScheduleState::Active);
    assert_eq!(fired.mode, ExecutionMode::Remote);
    assert!(read.summary.last_fired_at.is_some());
    assert_eq!(read.prompt, "Triage the inbox");
    assert_eq!(read.summary.name, created.name);
    assert!(
        sessions
            .sessions
            .iter()
            .any(|session| session.context_id == fired.context_id)
    );
}

#[tokio::test]
async fn a_pending_approval_is_listed_read_and_denied_with_feedback() {
    let view = approval(30);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let pending = client.pending_approvals().await.unwrap();
    let one = client.read_approval(&view.call_id).await.unwrap();
    let decided = client
        .decide_approval(
            &view,
            ApprovalDecision::Deny {
                feedback: Some("Not that file".to_owned()),
            },
        )
        .await
        .unwrap();
    let again = client
        .decide_approval(&view, ApprovalDecision::Allow)
        .await
        .unwrap();

    assert_eq!(pending.approvals, vec![view.clone()]);
    assert_eq!(one, view);
    assert_eq!(decided.recording, DecisionRecording::Recorded);
    assert_eq!(
        decided.outcome,
        ApprovalOutcome::Denied {
            feedback: Some("Not that file".to_owned())
        }
    );
    assert_eq!(again.recording, DecisionRecording::AlreadyDecided);
    assert_eq!(again.outcome, decided.outcome);
    let received = instance.decisions();
    assert_eq!(
        received[0].decision,
        ApprovalDecision::Deny {
            feedback: Some("Not that file".to_owned())
        }
    );
}

#[tokio::test]
async fn a_decision_made_elsewhere_first_returns_already_decided() {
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
    let (client, _token) = sign_in(&instance).await;

    let response = client
        .decide_approval(&view, ApprovalDecision::Deny { feedback: None })
        .await
        .unwrap();

    assert_eq!(response.recording, DecisionRecording::AlreadyDecided);
    assert_eq!(response.outcome, ApprovalOutcome::Allowed);
    assert_eq!(response.decided_at, decided_at);
    assert!(
        client
            .pending_approvals()
            .await
            .unwrap()
            .approvals
            .is_empty()
    );
}

#[tokio::test]
async fn a_decision_after_expiry_returns_expired_and_a_timeout() {
    let view = approval(-1);
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::pending(view.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let response = client
        .decide_approval(&view, ApprovalDecision::Allow)
        .await
        .unwrap();

    assert_eq!(response.recording, DecisionRecording::Expired);
    assert_eq!(response.outcome, ApprovalOutcome::TimedOut);
}

#[tokio::test]
async fn an_unscripted_approval_is_not_found_with_its_error_key() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (client, _token) = sign_in(&instance).await;

    let missing = client.read_approval(&CallId::generate()).await.unwrap_err();
    let no_session = client
        .read_session(&ContextId::generate())
        .await
        .unwrap_err();

    for error in [missing, no_session] {
        match error {
            PhoneError::NotFound(refusal) => {
                assert_eq!(refusal.status, 404);
                assert_eq!(refusal.error_key.as_deref(), Some("unscripted"));
            },
            other => panic!("expected not found, got {other:?}"),
        }
    }
}

fn registration(token: &str) -> RegisterPushTokenRequest {
    RegisterPushTokenRequest {
        provider: PushProvider::Fcm,
        token: PushToken::try_new(token).unwrap(),
        client: DeviceClientInfo {
            platform: DevicePlatform::Android,
            os_version: "15".to_owned(),
            app_version: semver::Version::new(1, 0, 0),
            app_id: AppIdentifier::try_new("io.example.app").unwrap(),
        },
    }
}

#[tokio::test]
async fn the_feed_is_read_marked_read_and_seen_and_the_push_token_is_refreshed_and_revoked() {
    let held = notification(&TestUser::default().user_id);
    let instance = ScriptedInstance::builder()
        .notification(held.clone())
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let feed = client
        .notification_feed(&FeedQuery::default())
        .await
        .unwrap();
    let seen = client
        .mark_notifications_seen(&MarkSeen {
            ids: vec![held.id.clone()],
        })
        .await
        .unwrap();
    let read = client
        .mark_notifications_read(&MarkRead {
            ids: vec![held.id.clone()],
            all: false,
        })
        .await
        .unwrap();
    let first = client
        .register_push_token(&registration("token-a"))
        .await
        .unwrap();
    let refreshed = client
        .register_push_token(&registration("token-b"))
        .await
        .unwrap();
    let live = instance.live_push_tokens();
    let revoked = client.revoke_push_token().await.unwrap();
    let revoked_again = client.revoke_push_token().await.unwrap();

    assert_eq!(feed.notifications.len(), 1);
    assert_eq!(feed.unread, 1);
    assert_eq!(seen.seen, 1);
    assert_eq!(read.ids, vec![held.id]);
    assert_eq!(read.unread, 0);
    assert_eq!(first.device_id, refreshed.device_id);
    assert_eq!(live, 1);
    assert!(revoked.revoked);
    assert!(!revoked_again.revoked);
    assert_eq!(instance.live_push_tokens(), 0);
    assert_eq!(requests_on(&instance, Route::PushToken).len(), 4);
}

#[tokio::test]
async fn a_session_is_renamed_archived_restored_and_deleted() {
    let ended = summary(ExecutionMode::Remote, SessionState::Completed, 1);
    let running = summary(ExecutionMode::Remote, SessionState::Running, 2);
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(ended.clone()))
        .session(SessionScript::new(running.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;
    let archived_only = SessionListQuery {
        archived: true,
        ..SessionListQuery::default()
    };

    let renamed = client
        .rename_session(&ended.context_id, "Quarterly notes")
        .await
        .unwrap();
    let archived = client
        .set_session_archived(&ended.context_id, true)
        .await
        .unwrap();
    let listed = client
        .list_sessions(&SessionListQuery::default())
        .await
        .unwrap();
    let shelved = client.list_sessions(&archived_only).await.unwrap();
    let restored = client
        .set_session_archived(&ended.context_id, false)
        .await
        .unwrap();
    let live = client.delete_session(&running.context_id).await;
    client.delete_session(&ended.context_id).await.unwrap();
    let left = client
        .list_sessions(&SessionListQuery::default())
        .await
        .unwrap();

    assert_eq!(renamed.title, "Quarterly notes");
    assert!(archived.archived);
    assert_eq!(listed.sessions.len(), 1);
    assert_eq!(listed.sessions[0].context_id, running.context_id);
    assert_eq!(shelved.sessions, vec![archived]);
    assert!(!restored.archived);
    assert!(live.is_err(), "a running session is not deleted");
    assert_eq!(left.sessions.len(), 1);
    assert_eq!(left.sessions[0].context_id, running.context_id);
}
