//! What the tests share: a `PhoneClient` signed in through the instance's
//! own PAT exchange, and contract values to seed the instance with.

use chrono::{TimeDelta, Utc};
use serde_json::Value;
use systemprompt_client::PhoneClient;
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, DocumentId, DocumentRevisionId, NotificationId, SessionToken,
    UserId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::{DriveDetail, DriveDocument, DriveRevision};
use systemprompt_models::notifications::{
    ActionPrompt, Attention, AttentionReason, DeliveryState, Notification, NotificationKind,
};
use systemprompt_models::sessions::{
    ApprovalSession, ApprovalView, ExecutionMode, SessionProvenance, SessionState, SessionSummary,
};
use systemprompt_scripted_instance::{RequestRecord, Route, ScriptedInstance};

pub(crate) const AGENT: &str = "scripted-agent";
pub(crate) const FINGERPRINT: &str = "phone-1";

/// The session token the instance mints for its own PAT, as the raw
/// string (so a test can look for it in an error's text), and a client
/// holding it.
pub(crate) async fn sign_in(instance: &ScriptedInstance) -> (PhoneClient, String) {
    let minted: Value = reqwest::Client::new()
        .post(format!(
            "{}{}",
            instance.base_url(),
            ApiPaths::BRIDGE_AUTH_PAT
        ))
        .bearer_auth(instance.pat().as_str())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = minted["token"].as_str().unwrap().to_owned();
    let client = PhoneClient::new(instance.base_url(), SessionToken::new(token.clone()))
        .unwrap()
        .with_device_fingerprint(FINGERPRINT);
    (client, token)
}

pub(crate) fn requests_on(instance: &ScriptedInstance, route: Route) -> Vec<RequestRecord> {
    instance
        .requests()
        .into_iter()
        .filter(|record| record.route == route)
        .collect()
}

pub(crate) fn agent() -> AgentName {
    AgentName::try_new(AGENT).unwrap()
}

pub(crate) fn summary(
    mode: ExecutionMode,
    state: SessionState,
    age_minutes: i64,
) -> SessionSummary {
    let at = Utc::now() - TimeDelta::minutes(age_minutes);
    SessionSummary {
        context_id: ContextId::generate(),
        title: format!("{mode} session {age_minutes}"),
        agent: agent(),
        mode,
        provenance: SessionProvenance::Instance,
        state,
        pending_approvals: 0,
        archived: false,
        created_at: at,
        updated_at: at,
    }
}

pub(crate) fn approval(expires_in_minutes: i64) -> ApprovalView {
    let now = Utc::now();
    ApprovalView {
        call_id: CallId::generate(),
        session: Some(ApprovalSession {
            context_id: ContextId::generate(),
            agent: agent(),
            mode: ExecutionMode::Remote,
            provenance: SessionProvenance::Instance,
        }),
        tool: "edit".to_owned(),
        target: None,
        summary: "Edit src/lib.rs".to_owned(),
        input_hash: String::new(),
        session_allow: true,
        widening: None,
        rule: None,
        proposal: None,
        requested_at: now - TimeDelta::minutes(5),
        expires_at: now + TimeDelta::minutes(expires_in_minutes),
    }
}

pub(crate) fn document(owner: &UserId) -> DriveDetail {
    let id = DocumentId::generate();
    let head = DocumentRevisionId::generate();
    let at = Utc::now().to_rfc3339();
    DriveDetail {
        document: DriveDocument {
            id: id.clone(),
            folder_id: None,
            name: "Plan".to_owned(),
            format: "markdown".to_owned(),
            mime_type: "text/markdown".to_owned(),
            head_revision_id: head.clone(),
            template_id: None,
            owner_user_id: owner.clone(),
            created_at: at.clone(),
            updated_at: at.clone(),
            size_bytes: Some(0),
            my_access: None,
        },
        head: DriveRevision {
            id: head,
            document_id: id,
            parent_revision_id: None,
            content_sha256: String::new(),
            author_user_id: owner.clone(),
            actor_kind: "user".to_owned(),
            origin_kind: "edit".to_owned(),
            message: None,
            created_at: at,
        },
        my_access: "owner".to_owned(),
        folder_path: None,
    }
}

pub(crate) fn notification(user: &UserId) -> Notification {
    let now = Utc::now();
    let kind = NotificationKind::new("approval.requested").unwrap();
    Notification {
        id: NotificationId::generate(),
        recipient: user.clone(),
        kind: kind.clone(),
        stream: None,
        actor: user.clone(),
        actor_is_agent: true,
        via_agent: Some(agent()),
        subjects: Vec::new(),
        attention: Attention::Human,
        attention_reason: AttentionReason::Default,
        action: ActionPrompt {
            prompt: "Review the call".to_owned(),
            open_url: None,
            document_id: None,
            comment_id: None,
            kind,
            actor: user.clone(),
        },
        title: "An approval is waiting".to_owned(),
        body: String::new(),
        coalesce_count: 1,
        first_event_at: now,
        last_event_at: now,
        created_at: now,
        read_at: None,
        seen_at: None,
        escalated_from: None,
        escalation_note: None,
        held_until: None,
        delivery_state: DeliveryState::Delivered,
    }
}
