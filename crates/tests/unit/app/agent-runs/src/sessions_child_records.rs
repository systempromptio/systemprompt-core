//! DB-backed tests for a sub-task's child session record: opened once under
//! the context derived from its parent, readable by the parent's owner, and
//! refused a steer. Each test uses its own user, device and context. Tests
//! fail when `DATABASE_URL` is unset.

use chrono::Utc;
use systemprompt_agent_runs::sessions::{
    PublishingDevice, SessionRepository, SessionService, SessionsError,
};
use systemprompt_identifiers::engine::{IdClock, SessionId as EngineSessionId};
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, MessageId, UserId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    ClientControl, ExecutionMode, PublishBatch, SessionCursor, SessionCustomEvent, SessionEvent,
    SessionOpenedPayload, SessionProvenance, TurnIndex,
};
use systemprompt_test_fixtures::test_db_pool;

struct Parent {
    service: SessionService,
    owner: UserId,
    context_id: ContextId,
}

async fn published_parent() -> Parent {
    let pool = test_db_pool().await;
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let service =
        SessionService::new(SessionRepository::new(&pool), None).admitting_device_sessions(true);
    let owner = crate::credentials::seed_user(&pool).await;
    let device_id = DeviceId::try_new(format!("device-{tag}")).expect("device id");
    let context_id = ContextId::generate();
    let custom = SessionCustomEvent::SessionOpened(SessionOpenedPayload {
        mode: ExecutionMode::Unrestricted,
        provenance: SessionProvenance::Device {
            device_id: device_id.clone(),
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
    service
        .ingest(
            PublishingDevice {
                owner: &owner,
                device_id: &device_id,
            },
            &context_id,
            &PublishBatch {
                events: vec![opened],
            },
        )
        .await
        .expect("opened");
    Parent {
        service,
        owner,
        context_id,
    }
}

fn child_of(parent: &Parent) -> ContextId {
    let child = EngineSessionId::mint(&IdClock::new());
    ContextId::derived_from_child_session(&parent.context_id, &child)
}

#[tokio::test]
async fn a_child_record_is_opened_once_and_read_by_the_parents_owner() {
    let parent = published_parent().await;
    let child = child_of(&parent);
    assert!(
        parent
            .service
            .open_child(&parent.context_id, &child)
            .await
            .expect("opened")
    );
    assert!(
        !parent
            .service
            .open_child(&parent.context_id, &child)
            .await
            .expect("opened again")
    );
    parent
        .service
        .owned(&parent.owner, &child)
        .await
        .expect("the owner reads the child");
}

#[tokio::test]
async fn a_steer_to_a_child_session_is_refused() {
    let parent = published_parent().await;
    let child = child_of(&parent);
    parent
        .service
        .open_child(&parent.context_id, &child)
        .await
        .expect("opened");
    let refused = parent
        .service
        .send_control(
            &parent.owner,
            &child,
            ClientControl::Steer {
                message_id: MessageId::new("msg-child-steer"),
                text: "look at the tests".into(),
                context: Vec::new(),
                activate: Vec::new(),
                agent: None,
                resume_agent: None,
            },
        )
        .await
        .expect_err("a child takes no steer");
    assert!(matches!(refused, SessionsError::ChildSession(_)));
}
