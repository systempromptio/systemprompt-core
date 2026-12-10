//! The permission gate one tool call asks before anything with side effects.
//!
//! The configured rules decide allow, deny or ask; an ask goes to the user
//! unless the session's approval stance is allow, and so does an allow when the
//! person's approval default is ask every time, which the stance never waives;
//! the first allowed request then goes to the Governor for its verdict, and to
//! the admitted extensions' reviewers once the Governor allowed it. A call the
//! user allowed when asked is held: its MCP `tools/call` names the held call. A
//! call held with its tool's own input is first judged by that tool
//! (`Tool::check_held`), and one it refuses is never put to the user.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::config::{AgentDef, Loaded, Ruleset};
use crate::store::SessionId;
use crate::tools::{PermissionGate, Tool, ToolError};
use async_trait::async_trait;
use parking_lot::Mutex;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::session::permission::PermissionRequest;
use systemprompt_models::session::rules::{Action, Rule};
use systemprompt_models::session::run::{
    PLAN_TOOL, PlanDecision, PlanProposal, Question, QuestionAsk,
};
use systemprompt_models::sessions::HeldTarget;
use systemprompt_traits::CancellationToken;
use tokio::sync::OnceCell;

use crate::run::events::{PermissionAsk, Reply};
use crate::run::governor::{ToolCall, Verdict};
use crate::run::inner::Inner;
use crate::run::session::{meta, plan};

pub(crate) struct Gate {
    inner: Arc<Inner>,
    session: SessionId,
    agent: AgentDef,
    config: Arc<Loaded>,
    governed: ToolCall,
    cancel: CancellationToken,
    verdict: OnceCell<Verdict>,
    policy: Mutex<Option<String>>,
    rejection_feedback: Mutex<Option<String>>,
    rule_denied: AtomicBool,
    held: AtomicBool,
    target: Option<HeldTarget>,
    // JSON: the input a held call is held with, when the tool names one.
    held_input: Option<serde_json::Value>,
    checker: Option<Arc<dyn Tool>>,
}

impl Gate {
    pub(crate) fn new(
        inner: Arc<Inner>,
        agent: AgentDef,
        config: Arc<Loaded>,
        governed: ToolCall,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            inner,
            session: governed.session_id.clone(),
            agent,
            config,
            governed,
            cancel,
            verdict: OnceCell::new(),
            policy: Mutex::new(None),
            rejection_feedback: Mutex::new(None),
            rule_denied: AtomicBool::new(false),
            held: AtomicBool::new(false),
            target: None,
            held_input: None,
            checker: None,
        }
    }

    pub(crate) fn targeting(mut self, target: Option<HeldTarget>) -> Self {
        self.target = target;
        self
    }

    // JSON: the input the tool holds the call with instead of the model's.
    pub(crate) fn holding(mut self, input: Option<serde_json::Value>) -> Self {
        self.held_input = input;
        self
    }

    pub(crate) fn checking(mut self, tool: Arc<dyn Tool>) -> Self {
        self.checker = Some(tool);
        self
    }

    pub(crate) fn policy_denial(&self) -> Option<String> {
        self.policy.lock().clone()
    }

    pub(crate) fn rejection_feedback(&self) -> Option<String> {
        self.rejection_feedback.lock().clone()
    }

    pub(crate) fn rule_denial(&self) -> bool {
        self.rule_denied.load(Ordering::Acquire)
    }

    pub(crate) fn reviewed(&self) -> bool {
        self.verdict.initialized()
    }

    async fn ask_user(&self, request: &PermissionRequest) -> Result<(), ToolError> {
        if let (Some(tool), Some(held)) = (&self.checker, &self.held_input) {
            tokio::select! {
                () = self.cancel.cancelled() => return Err(ToolError::Aborted),
                checked = tool.check_held(held) => checked?,
            }
        }
        let ask = PermissionAsk {
            id: PermissionId::mint(self.inner.store.ids()),
            session: self.session.clone(),
            call_id: self.governed.call_id.clone(),
            tool: self.governed.tool.clone(),
            permission: request.permission.clone(),
            patterns: request.patterns.clone(),
            always: request.always.clone(),
            title: request.title.clone(),
            metadata: request.metadata.clone(),
            input: self
                .held_input
                .clone()
                .unwrap_or_else(|| self.governed.input.clone()),
            target: self.target.clone(),
        };
        match self
            .inner
            .asks
            .permission(&self.inner, ask, &self.cancel)
            .await
        {
            None => Err(ToolError::Aborted),
            Some(Reply::Once) => {
                self.held.store(true, Ordering::Release);
                Ok(())
            },
            Some(Reply::Always) => {
                self.held.store(true, Ordering::Release);
                self.remember(request).await;
                Ok(())
            },
            Some(Reply::Reject { feedback }) => {
                *self.rejection_feedback.lock() = feedback;
                Err(ToolError::Rejected)
            },
        }
    }

    async fn remember(&self, request: &PermissionRequest) {
        let granted: Ruleset = request
            .always
            .iter()
            .map(|pattern| Rule::new(request.permission.clone(), pattern.clone(), Action::Allow))
            .collect();
        if let Err(error) = self.inner.add_session_rules(&self.session, &granted).await {
            tracing::warn!(session = %self.session, error = %error, "approval not remembered");
        }
    }

    async fn stance_allows(&self) -> Result<bool, ToolError> {
        let session = self.inner.session(&self.session).await.map_err(|error| {
            ToolError::caused("could not read the session's approval stance", error)
        })?;
        Ok(!meta::approval(&session).asks())
    }

    async fn review(&self) -> Result<(), ToolError> {
        let verdict = self
            .verdict
            .get_or_init(|| async { self.inner.governed.tool_before(&self.governed).await })
            .await;
        match verdict {
            Verdict::Allow => Ok(()),
            Verdict::Deny { reason } => {
                *self.policy.lock() = Some(reason.clone());
                let tool = &self.governed.tool;
                tracing::info!(session = %self.session, tool = %tool, "tool call denied by policy");
                Err(ToolError::Denied {
                    reason: reason.clone(),
                })
            },
        }
    }
}

#[async_trait]
impl PermissionGate for Gate {
    async fn ask(&self, request: PermissionRequest) -> Result<(), ToolError> {
        let session_rules = self
            .inner
            .session_rules(&self.session)
            .await
            .map_err(|error| ToolError::caused("could not read the session's approvals", error))?;
        let rules = self.config.rules_for(&self.agent, &session_rules);
        match rules.evaluate_all(
            &request.permission,
            request.patterns.iter().map(String::as_str),
        ) {
            Action::Deny => {
                self.rule_denied.store(true, Ordering::Release);
                let patterns = request.patterns.join(", ");
                let reason = format!("a rule denies {} for {patterns}", request.permission);
                return Err(ToolError::Denied { reason });
            },
            Action::Ask => {
                let every_time = self.inner.governed.approval_default().asks_every_time();
                if every_time || !self.stance_allows().await? {
                    self.ask_user(&request).await?;
                }
            },
            Action::Allow if self.inner.governed.approval_default().asks_every_time() => {
                self.ask_user(&request).await?;
            },
            Action::Allow => {},
        }
        self.review().await
    }

    fn held(&self) -> bool {
        self.held.load(Ordering::Acquire)
    }

    async fn ask_owner(&self, request: PermissionRequest) -> Result<(), ToolError> {
        self.ask_user(&request).await
    }

    async fn ask_questions(&self, questions: Vec<Question>) -> Result<Vec<Vec<String>>, ToolError> {
        let ask = QuestionAsk {
            id: QuestionId::mint(self.inner.store.ids()),
            session: self.session.clone(),
            call_id: self.governed.call_id.clone(),
            questions,
        };
        match self
            .inner
            .asks
            .question(&self.inner, ask, &self.cancel)
            .await
        {
            None => Err(ToolError::Aborted),
            Some(None) => Err(ToolError::Rejected),
            Some(Some(answers)) => Ok(answers),
        }
    }

    // Why: the plan is itself the question, so no permission request precedes
    // it; a plan agent whose rules deny the tool is never offered it.
    async fn present_plan(&self, proposal: PlanProposal) -> Result<PlanDecision, ToolError> {
        if self.governed.tool != PLAN_TOOL {
            return Err(ToolError::Rejected);
        }
        self.review().await?;
        let answers = self.ask_questions(vec![proposal.question()]).await?;
        let decision = PlanDecision::from_answers(&answers);
        if decision == PlanDecision::Accepted {
            plan::accept(&self.inner, &self.session, &self.config, &proposal)
                .await
                .map_err(|error| {
                    ToolError::caused("the plan was accepted but could not be started", error)
                })?;
        }
        Ok(decision)
    }
}
