//! The fakes the messaging leg tests share: a session issuer that records
//! what it issued and attests only what it has not revoked, an agent dispatch
//! that records each request's session and bearer, and the leg built over
//! both.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use systemprompt_agent_entry::messaging::MessagingError;
use systemprompt_agent_entry::messaging::a2a::{A2aLeg, A2aTokenIssuer, AgentTurn};
use systemprompt_agent_entry::messaging::session::UserSessions;
use systemprompt_identifiers::{
    AgentName, ClientId, ContextId, JwtToken, SessionId, SessionSource, TraceId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::a2a::dispatch::{AgentDispatch, AgentDispatchError};
use systemprompt_models::late_bound::LateRead;
use systemprompt_security::keys::{SigningKeys, TokenSigningKey};
use systemprompt_traits::{
    BrowserSession, IssuedSession, SessionAnalytics, SessionIssueError, SessionIssuer,
};
use systemprompt_users::{AccountKind, User, UserStatus};

pub(crate) fn reply() -> String {
    systemprompt_test_fixtures::agent_reply_response_json("hi").to_string()
}

#[derive(Default)]
pub(crate) struct RecordingIssuer {
    pub(crate) refuse: bool,
    pub(crate) issued: Mutex<Vec<(UserId, SessionSource)>>,
    pub(crate) active: Mutex<HashSet<SessionId>>,
}

impl RecordingIssuer {
    pub(crate) fn issued(&self) -> Vec<(UserId, SessionSource)> {
        self.issued.lock().expect("issued").clone()
    }

    pub(crate) fn revoke(&self, session_id: &SessionId) {
        self.active.lock().expect("active").remove(session_id);
    }
}

#[async_trait]
impl SessionIssuer for RecordingIssuer {
    async fn anonymous_user(
        &self,
        _analytics: &SessionAnalytics,
    ) -> Result<(UserId, String), SessionIssueError> {
        Err(SessionIssueError::Unavailable)
    }

    async fn issue_anonymous(
        &self,
        _analytics: &SessionAnalytics,
        _client_id: &ClientId,
        _source: SessionSource,
    ) -> Result<IssuedSession, SessionIssueError> {
        Err(SessionIssueError::Unavailable)
    }

    async fn issue_for_user(
        &self,
        user_id: &UserId,
        _analytics: &SessionAnalytics,
        source: SessionSource,
    ) -> Result<SessionId, SessionIssueError> {
        if self.refuse {
            return Err(SessionIssueError::Unavailable);
        }
        let session_id = SessionId::generate();
        self.issued
            .lock()
            .expect("issued")
            .push((user_id.clone(), source));
        self.active
            .lock()
            .expect("active")
            .insert(session_id.clone());
        Ok(session_id)
    }

    fn mint_anonymous_jwt(
        &self,
        _user_id: &UserId,
        _session_id: &SessionId,
        _client_id: &ClientId,
    ) -> Result<JwtToken, SessionIssueError> {
        Err(SessionIssueError::Unavailable)
    }

    fn verify_browser_token(&self, _token: &str) -> Option<BrowserSession> {
        None
    }

    async fn attest(
        &self,
        session_id: &SessionId,
        _user_id: &UserId,
        _route: &str,
    ) -> Result<(), SessionIssueError> {
        if self.active.lock().expect("active").contains(session_id) {
            Ok(())
        } else {
            Err(SessionIssueError::Unavailable)
        }
    }
}

pub(crate) struct Sent {
    pub(crate) session_id: SessionId,
    pub(crate) bearer: String,
}

pub(crate) struct CapturingDispatch {
    reply: Result<String, u16>,
    pub(crate) sent: Mutex<Vec<Sent>>,
}

#[async_trait]
impl AgentDispatch for CapturingDispatch {
    async fn send(
        &self,
        _agent: &AgentName,
        _body: Vec<u8>,
        context: RequestContext,
    ) -> Result<Vec<u8>, AgentDispatchError> {
        self.sent.lock().expect("sent").push(Sent {
            session_id: context.session_id().clone(),
            bearer: context
                .auth_token()
                .map(|token| token.as_str().to_owned())
                .unwrap_or_default(),
        });
        match &self.reply {
            Ok(body) => Ok(body.clone().into_bytes()),
            Err(status) => Err(AgentDispatchError::Refused {
                status: *status,
                excerpt: "Invalid JWT token: Session missing or revoked".to_owned(),
            }),
        }
    }
}

pub(crate) struct Rig {
    pub(crate) issuer: Arc<RecordingIssuer>,
    pub(crate) dispatch: Arc<CapturingDispatch>,
    pub(crate) leg: A2aLeg,
}

pub(crate) fn rig(issuer: RecordingIssuer, reply: Result<String, u16>) -> Rig {
    let issuer = Arc::new(issuer);
    let dispatch = Arc::new(CapturingDispatch {
        reply,
        sent: Mutex::new(Vec::new()),
    });
    let keys = SigningKeys::new(TokenSigningKey::generate_ed25519().expect("key"), &[7; 32])
        .expect("signing keys");
    let bound: Arc<dyn AgentDispatch> = dispatch.clone();
    let leg = A2aLeg {
        tokens: A2aTokenIssuer {
            issuer: "https://issuer.test".to_owned(),
            keys,
        },
        sessions: UserSessions::new(issuer.clone()),
        dispatch: LateRead::bound(bound),
    };
    Rig {
        issuer,
        dispatch,
        leg,
    }
}

pub(crate) fn user(name: &str) -> User {
    User {
        id: UserId::generate(),
        name: name.to_owned(),
        email: format!("{name}@example.test"),
        full_name: None,
        display_name: None,
        status: UserStatus::Active,
        email_verified: true,
        roles: vec!["user".to_owned()],
        avatar_url: None,
        is_bot: false,
        is_scanner: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        account_kind: AccountKind::default(),
    }
}

pub(crate) async fn turn(leg: &A2aLeg, user: &User) -> Result<String, MessagingError> {
    let agent = AgentName::try_new("assistant").expect("agent name");
    leg.send(AgentTurn {
        user,
        agent: &agent,
        context_id: &ContextId::generate(),
        text: "hello",
        trace_id: TraceId::generate(),
    })
    .await
}
