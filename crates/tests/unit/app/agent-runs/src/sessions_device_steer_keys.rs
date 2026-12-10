//! DB-backed tests for a steer sent again under its message id to a session
//! a device runs: the device's queue holds it once, the retry answers
//! `AlreadyQueued`, and another message id is queued as another command. A
//! steer that expired before any device read returned it is queued again by
//! the retry, once; one a read returned is not queued again.
//! Each test uses its own user, device and context. Tests fail when
//! `DATABASE_URL` is unset.

use chrono::Utc;
use systemprompt_agent_runs::sessions::{
    ControlDelivery, PublishingDevice, SessionRepository, SessionService,
};
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, MessageId, UserId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    ClientControl, DeviceControl, ExecutionMode, PublishBatch, SessionCursor, SessionCustomEvent,
    SessionEvent, SessionOpenedPayload, SessionProvenance, TurnIndex,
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

    async fn steer(&self, key: &str) -> ControlDelivery {
        self.service
            .send_control(
                &self.owner,
                &self.context_id,
                ClientControl::Steer {
                    message_id: MessageId::new(key),
                    text: "look at the tests".into(),
                    context: Vec::new(),
                    activate: Vec::new(),
                    agent: None,
                    resume_agent: None,
                },
            )
            .await
            .expect("sent")
    }

    async fn expire_steers(&self) {
        sqlx::query(
            "UPDATE session_control_queue SET created_at = NOW() - INTERVAL '2 hours', \
             expires_at = NOW() - INTERVAL '1 hour' WHERE context_id = $1 AND command_kind = 'steer'",
        )
        .bind(self.context_id.as_str())
        .execute(self.service.repository().pool())
        .await
        .expect("expire steers");
    }

    async fn queued_keys(&self) -> Vec<MessageId> {
        self.service
            .device_controls(self.caller(), None)
            .await
            .expect("listed")
            .commands
            .into_iter()
            .filter_map(|queued| match queued.command {
                DeviceControl::Steer { message_id, .. } => Some(message_id),
                _ => None,
            })
            .collect()
    }
}

async fn published_device() -> Device {
    let pool = test_db_pool().await;
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let d = Device {
        service: SessionService::new(SessionRepository::new(&pool), None)
            .admitting_device_sessions(true),
        owner: crate::credentials::seed_user(&pool).await,
        device_id: DeviceId::try_new(format!("device-{tag}")).expect("device id"),
        context_id: ContextId::generate(),
    };
    let custom = SessionCustomEvent::SessionOpened(SessionOpenedPayload {
        mode: ExecutionMode::Unrestricted,
        provenance: SessionProvenance::Device {
            device_id: d.device_id.clone(),
        },
        agent: Some(AgentName::new("developer")),
    });
    let generic: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(&custom).expect("custom")).expect("generic");
    let opened = SessionEvent {
        seq: SessionCursor(0),
        turn: TurnIndex(0),
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(generic)),
        },
    };
    d.service
        .ingest(
            d.caller(),
            &d.context_id,
            &PublishBatch {
                events: vec![opened],
            },
        )
        .await
        .expect("opened");
    d
}

#[tokio::test]
async fn a_steer_sent_again_under_its_id_is_queued_for_the_device_once() {
    let d = published_device().await;
    assert!(matches!(
        d.steer("msg-device-retry").await,
        ControlDelivery::Queued { .. }
    ));
    assert_eq!(
        d.steer("msg-device-retry").await,
        ControlDelivery::AlreadyQueued
    );
    assert_eq!(
        d.queued_keys().await,
        vec![MessageId::new("msg-device-retry")]
    );
}

#[tokio::test]
async fn steers_under_two_ids_are_two_commands() {
    let d = published_device().await;
    d.steer("msg-device-one").await;
    d.steer("msg-device-two").await;
    assert_eq!(
        d.queued_keys().await,
        vec![
            MessageId::new("msg-device-one"),
            MessageId::new("msg-device-two")
        ]
    );
}

#[tokio::test]
async fn a_steer_that_expired_unread_is_queued_again_by_its_retry_once() {
    let d = published_device().await;
    let ControlDelivery::Queued { seq: first, .. } = d.steer("msg-device-expired").await else {
        panic!("the first steer is queued");
    };
    d.expire_steers().await;
    assert!(d.queued_keys().await.is_empty());
    let ControlDelivery::Queued { seq: again, .. } = d.steer("msg-device-expired").await else {
        panic!("the retry queues the expired steer again");
    };
    assert!(again > first);
    assert_eq!(
        d.steer("msg-device-expired").await,
        ControlDelivery::AlreadyQueued
    );
    assert_eq!(
        d.queued_keys().await,
        vec![MessageId::new("msg-device-expired")]
    );
}

#[tokio::test]
async fn a_steer_a_device_read_returned_is_not_queued_again_after_it_expires() {
    let d = published_device().await;
    d.steer("msg-device-read").await;
    assert_eq!(
        d.queued_keys().await,
        vec![MessageId::new("msg-device-read")]
    );
    d.expire_steers().await;
    assert_eq!(
        d.steer("msg-device-read").await,
        ControlDelivery::AlreadyQueued
    );
    assert!(d.queued_keys().await.is_empty());
}
