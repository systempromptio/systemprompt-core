//! DB-backed tests for a device's side of its local sessions on the
//! instance: the ingest of a published log (ordered, duplicates skipped, gaps,
//! other devices and an instance that does not admit device sessions
//! refused, another user's session answered as an absent one, an ended one
//! refused), the control queued for the device (listed after a cursor,
//! acknowledged once, listed again after a reconnect, refused unless
//! admitted) and presence (a quiet
//! device's live session reads as offline). Each test uses its own user,
//! device and context. Tests fail when `DATABASE_URL` is unset.

use chrono::Utc;
use systemprompt_agent_runs::sessions::{
    PublishingDevice, SessionRepository, SessionService, SessionsError,
};
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, MessageId, UserId};
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, StepStartedPayload,
};
use systemprompt_models::sessions::{
    ClientControl, ControlAck, DeviceControl, ExecutionMode, PublishBatch, SessionCursor,
    SessionCustomEvent, SessionEvent, SessionOpenedPayload, SessionProvenance, SessionState,
    TurnIndex,
};
use systemprompt_test_fixtures::test_db_pool;

struct Device {
    service: SessionService,
    owner: UserId,
    device_id: DeviceId,
    context_id: ContextId,
}

impl Device {
    fn caller(&self) -> PublishingDevice<'_> {
        PublishingDevice {
            owner: &self.owner,
            device_id: &self.device_id,
        }
    }
}

async fn device(admit: bool) -> Device {
    let pool = test_db_pool().await;
    let tag = uuid::Uuid::new_v4().simple().to_string();
    Device {
        service: SessionService::new(SessionRepository::new(&pool), None)
            .admitting_device_sessions(admit),
        owner: crate::credentials::seed_user(&pool).await,
        device_id: DeviceId::try_new(format!("device-{tag}")).expect("device id"),
        context_id: ContextId::generate(),
    }
}

fn opened(device_id: &DeviceId) -> SessionEvent {
    let custom = SessionCustomEvent::SessionOpened(SessionOpenedPayload {
        mode: ExecutionMode::Unrestricted,
        provenance: SessionProvenance::Device {
            device_id: device_id.clone(),
        },
        agent: Some(AgentName::new("developer")),
    });
    let generic: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(&custom).expect("custom")).expect("generic");
    SessionEvent {
        seq: SessionCursor(0),
        turn: TurnIndex(0),
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(generic)),
        },
    }
}

fn step(seq: u64) -> SessionEvent {
    SessionEvent {
        seq: SessionCursor(seq),
        turn: TurnIndex(0),
        event: AgUiEvent::StepStarted {
            timestamp: Utc::now(),
            payload: StepStartedPayload {
                step_name: format!("step-{seq}"),
            },
        },
    }
}

async fn published(d: &Device) -> Vec<SessionEvent> {
    let events = vec![opened(&d.device_id), step(1), step(2)];
    let ack = d
        .service
        .ingest(
            d.caller(),
            &d.context_id,
            &PublishBatch {
                events: events.clone(),
            },
        )
        .await
        .expect("first upload");
    assert_eq!(ack.acknowledged, Some(SessionCursor(2)));
    events
}

#[tokio::test]
async fn ingest_records_in_order_and_creates_a_device_reported_record() {
    let d = device(true).await;
    published(&d).await;
    let ack = d
        .service
        .ingest(
            d.caller(),
            &d.context_id,
            &PublishBatch {
                events: vec![step(3), step(4)],
            },
        )
        .await
        .expect("continuation");
    assert_eq!(ack.acknowledged, Some(SessionCursor(4)));
    let session = d
        .service
        .owned(&d.owner, &d.context_id)
        .await
        .expect("record");
    assert!(session.summary.provenance.is_device_reported());
    assert_eq!(session.summary.mode, ExecutionMode::Unrestricted);
    let seqs: Vec<u64> = d
        .service
        .client_events_after(&d.context_id, None, 50)
        .await
        .expect("log")
        .into_iter()
        .map(|event| event.seq.0)
        .collect();
    assert_eq!(seqs, vec![0, 1, 2, 3, 4]);
}

#[tokio::test]
async fn ingest_skips_what_the_instance_already_holds() {
    let d = device(true).await;
    let events = published(&d).await;
    let mut resent = events[1..].to_vec();
    resent.push(step(3));
    let ack = d
        .service
        .ingest(d.caller(), &d.context_id, &PublishBatch { events: resent })
        .await
        .expect("resend");
    assert_eq!(ack.acknowledged, Some(SessionCursor(3)));
    let held = d
        .service
        .client_events_after(&d.context_id, None, 50)
        .await
        .expect("log");
    assert_eq!(held.len(), 4);
}

#[tokio::test]
async fn ingest_refuses_a_gap_after_the_cursor() {
    let d = device(true).await;
    published(&d).await;
    let refused = d
        .service
        .ingest(
            d.caller(),
            &d.context_id,
            &PublishBatch {
                events: vec![step(4)],
            },
        )
        .await
        .expect_err("gap");
    assert!(matches!(
        refused,
        SessionsError::PublishGap {
            acknowledged: Some(2),
            ..
        }
    ));
}

#[tokio::test]
async fn ingest_refuses_another_device() {
    let d = device(true).await;
    published(&d).await;
    let other = DeviceId::try_new(format!("{}-other", d.device_id.as_str())).expect("device id");
    let refused = d
        .service
        .ingest(
            PublishingDevice {
                owner: &d.owner,
                device_id: &other,
            },
            &d.context_id,
            &PublishBatch {
                events: vec![step(3)],
            },
        )
        .await
        .expect_err("not owner");
    assert!(matches!(refused, SessionsError::PublishUnopened(_)));
}

#[tokio::test]
async fn another_users_session_is_refused_as_an_absent_one_is() {
    let d = device(true).await;
    published(&d).await;
    let stranger = device(true).await;
    let held = d
        .service
        .ingest(
            stranger.caller(),
            &d.context_id,
            &PublishBatch {
                events: vec![step(3)],
            },
        )
        .await
        .expect_err("held by another user");
    let absent = stranger
        .service
        .ingest(
            stranger.caller(),
            &stranger.context_id,
            &PublishBatch {
                events: vec![step(3)],
            },
        )
        .await
        .expect_err("absent");
    assert!(matches!(held, SessionsError::PublishUnopened(_)));
    assert!(matches!(absent, SessionsError::PublishUnopened(_)));
}

#[tokio::test]
async fn ingest_into_an_ended_session_is_refused() {
    let d = device(true).await;
    published(&d).await;
    d.service
        .update_state(&d.context_id, SessionState::Completed)
        .await
        .expect("ended");
    let refused = d
        .service
        .ingest(
            d.caller(),
            &d.context_id,
            &PublishBatch {
                events: vec![step(3)],
            },
        )
        .await
        .expect_err("ended");
    assert!(matches!(refused, SessionsError::PublishEnded(_)));
}

#[tokio::test]
async fn control_is_refused_unless_admitted() {
    let d = device(false).await;
    let listed = d.service.device_controls(d.caller(), None).await;
    assert!(matches!(listed, Err(SessionsError::PublishNotAdmitted)));
    let acked = d
        .service
        .acknowledge_controls(d.caller(), ControlAck { through: 0 })
        .await;
    assert!(matches!(acked, Err(SessionsError::PublishNotAdmitted)));
}

#[tokio::test]
async fn ingest_is_refused_unless_admitted() {
    let d = device(false).await;
    let refused = d
        .service
        .ingest(
            d.caller(),
            &d.context_id,
            &PublishBatch {
                events: vec![opened(&d.device_id)],
            },
        )
        .await
        .expect_err("not admitted");
    assert!(matches!(refused, SessionsError::PublishNotAdmitted));
    let absent = d.service.owned(&d.owner, &d.context_id).await;
    assert!(matches!(absent, Err(SessionsError::SessionNotFound(_))));
}

#[tokio::test]
async fn control_is_listed_after_the_cursor_and_acknowledged_once() {
    let d = device(true).await;
    published(&d).await;
    d.service
        .send_control(
            &d.owner,
            &d.context_id,
            ClientControl::Steer {
                message_id: MessageId::new("msg-ingest-steer"),
                text: "look at the tests".into(),
                context: Vec::new(),
                activate: Vec::new(),
                agent: None,
                resume_agent: None,
            },
        )
        .await
        .expect("queued");
    let batch = d
        .service
        .device_controls(d.caller(), None)
        .await
        .expect("listed");
    assert_eq!(batch.commands.len(), 1);
    let first = &batch.commands[0];
    assert_eq!(first.context_id, d.context_id);
    assert!(matches!(first.command, DeviceControl::Steer { .. }));
    let after = d
        .service
        .device_controls(d.caller(), Some(first.seq))
        .await
        .expect("after cursor");
    assert!(after.commands.is_empty());
    let ack = ControlAck { through: first.seq };
    assert_eq!(
        d.service
            .acknowledge_controls(d.caller(), ack)
            .await
            .expect("ack"),
        1
    );
    assert_eq!(
        d.service
            .acknowledge_controls(d.caller(), ack)
            .await
            .expect("second ack"),
        0
    );
    let replayed = d
        .service
        .device_controls(d.caller(), None)
        .await
        .expect("reconnect");
    assert_eq!(replayed.commands.len(), 1);
    assert_eq!(replayed.commands[0].seq, first.seq);
}

#[tokio::test]
async fn another_device_reads_none_of_the_queue() {
    let d = device(true).await;
    published(&d).await;
    d.service
        .send_control(&d.owner, &d.context_id, ClientControl::Cancel)
        .await
        .expect("queued");
    let other = DeviceId::try_new(format!("{}-other", d.device_id.as_str())).expect("device id");
    let batch = d
        .service
        .device_controls(
            PublishingDevice {
                owner: &d.owner,
                device_id: &other,
            },
            None,
        )
        .await
        .expect("listed");
    assert!(batch.commands.is_empty());
}

#[tokio::test]
async fn a_quiet_device_reads_as_offline() {
    let d = device(true).await;
    published(&d).await;
    let live = d
        .service
        .owned(&d.owner, &d.context_id)
        .await
        .expect("live");
    assert_ne!(live.summary.state, SessionState::Offline);
    sqlx::query(
        "UPDATE session_records SET device_seen_at = NOW() - INTERVAL '1 hour' WHERE context_id = $1",
    )
    .bind(d.context_id.as_str())
    .execute(d.service.repository().pool())
    .await
    .expect("age presence");
    let quiet = d
        .service
        .owned(&d.owner, &d.context_id)
        .await
        .expect("quiet");
    assert_eq!(quiet.summary.state, SessionState::Offline);
    d.service
        .device_controls(d.caller(), None)
        .await
        .expect("poll");
    let back = d
        .service
        .owned(&d.owner, &d.context_id)
        .await
        .expect("back");
    assert_ne!(back.summary.state, SessionState::Offline);
}
