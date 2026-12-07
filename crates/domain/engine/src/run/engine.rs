//! The engine handle the shell holds: construction, the session operations and
//! shutdown.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

use crate::config::{AgentDef, AgentOverride, Command, Ruleset, Skill};
use crate::environment::ExecutionMode;
use crate::mcp::StatusMap;
use crate::store::{MessageId, SessionId, Store};
use crate::workspace::FileDiff;
use crate::workspace::isolation::Cleanup;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::session::run::ModelSpec;
use systemprompt_models::session::{MessagePage, MessageWithParts, Session};
use systemprompt_traits::CancellationToken;
use tokio::sync::broadcast;

use crate::run::error::EngineError;
use crate::run::events::{EngineEvent, PermissionAsk, Reply, RunStatus};
use crate::run::inner::{Inner, project_name};
use crate::run::options::EngineOptions;
use crate::run::session::{self, Admitted, CommandInput, CommandOutcome, PromptInput};
use crate::run::start::{self, ProcessConfinement, SessionStart};
use systemprompt_models::session::run::{CommandInfo, QuestionAsk};

const GENERATION_POLL: Duration = Duration::from_secs(2);
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// The agent engine. Cheap to clone; every clone drives the same sessions.
/// Create it inside a tokio runtime and call [`Engine::shutdown`] before the
/// runtime ends.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("store", &self.inner.store)
            .finish_non_exhaustive()
    }
}

impl Engine {
    pub fn new(options: EngineOptions) -> Result<Self, EngineError> {
        tokio::runtime::Handle::try_current().map_err(EngineError::NoRuntime)?;
        let inner = Inner::new(options);
        let weak = Arc::downgrade(&inner);
        let poll = move |cancel| poll_generation(weak, cancel);
        inner.tasks.spawn_cancellable("model generation poll", poll);
        tracing::info!(models = inner.models().len(), "engine started");
        Ok(Self { inner })
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.inner.events.subscribe()
    }

    // Why: The host's own patch over one agent, applied above every settings
    // layer each time a directory's configuration is loaded, so it holds for
    // directories opened after this call; a later patch for the same agent
    // replaces it.
    pub fn override_agent(&self, agent: &str, patch: AgentOverride) {
        let mut overrides = self.inner.agent_overrides.write();
        overrides.retain(|(name, _)| name != agent);
        overrides.push((agent.to_owned(), patch));
    }

    pub async fn create(&self, directory: &Path) -> Result<Session, EngineError> {
        session::create(&self.inner, directory, None, None, None).await
    }

    pub async fn create_ruled(
        &self,
        directory: &Path,
        rules: &Ruleset,
    ) -> Result<Session, EngineError> {
        let created = session::create(&self.inner, directory, None, None, None).await?;
        self.inner.add_session_rules(&created.id, rules).await?;
        self.inner.session(&created.id).await
    }

    pub async fn start(&self, request: SessionStart<'_>) -> Result<Session, EngineError> {
        start::start(&self.inner, request).await
    }

    // Why: States the confinement the launcher started this process in. Refused
    // unless the kernel confirms the process is confined by that policy.
    pub fn confine(&self, confinement: ProcessConfinement) -> Result<(), EngineError> {
        self.inner
            .confined
            .declare(confinement)
            .map_err(|reason| EngineError::Unconfined {
                mode: ExecutionMode::Sandboxed,
                reason,
            })
    }

    // Why: Continues a confined session in a relaunched runtime, its record
    // rewritten from the launcher's statement. What policy a relaunch gets is
    // the launcher's decision from its own store, never this engine's.
    pub async fn resume(&self, session: &SessionId) -> Result<Session, EngineError> {
        start::resume(&self.inner, session).await
    }

    // Why: Gives up a session's writer slot when it ends, so another session
    // may write in its checkout; the session takes it again at its next
    // prompt if no other writer holds it then.
    pub async fn release_writer(&self, session: &SessionId) -> Result<(), EngineError> {
        start::release_writer(&self.inner, session).await
    }

    pub async fn remove_working_copy(
        &self,
        session: &SessionId,
        cleanup: Cleanup,
    ) -> Result<bool, EngineError> {
        start::remove_working_copy(&self.inner, session, cleanup).await
    }

    pub async fn list(&self, directory: &Path) -> Result<Vec<Session>, EngineError> {
        let dir = self.inner.dir(directory).await?;
        let root = dir.config().worktree.root.clone();
        let name = project_name(&root);
        let project = self
            .inner
            .db
            .run(move |store| store.ensure_project(&root, &name))
            .await?;
        self.inner
            .db
            .run(move |store| store.root_sessions(&project.id, false))
            .await
    }

    pub async fn get(&self, session: &SessionId) -> Result<Option<Session>, EngineError> {
        let id = session.clone();
        self.inner.db.run(move |store| store.get_session(&id)).await
    }

    pub async fn messages(
        &self,
        session: &SessionId,
    ) -> Result<Vec<MessageWithParts>, EngineError> {
        let id = session.clone();
        self.inner
            .db
            .run(move |store| store.messages(&id, &MessagePage::all()))
            .await
    }

    pub fn status(&self, session: &SessionId) -> RunStatus {
        self.inner.runs.status(session)
    }

    pub async fn prompt(&self, input: PromptInput) -> Result<Admitted, EngineError> {
        session::admit::prompt(&self.inner, input).await
    }

    pub async fn command(&self, input: CommandInput) -> Result<CommandOutcome, EngineError> {
        session::commands::run(&self.inner, input).await
    }

    pub fn abort(&self, session: &SessionId) -> bool {
        self.inner.runs.abort(session)
    }

    pub async fn revert(
        &self,
        session: &SessionId,
        message: &MessageId,
    ) -> Result<Session, EngineError> {
        session::revert::revert(&self.inner, session, message).await
    }

    pub async fn unrevert(&self, session: &SessionId) -> Result<Session, EngineError> {
        session::revert::unrevert(&self.inner, session).await
    }

    pub async fn fork(
        &self,
        session: &SessionId,
        before: Option<&MessageId>,
    ) -> Result<Session, EngineError> {
        start::fork(&self.inner, session, before).await
    }

    pub async fn delete(&self, session: &SessionId) -> Result<bool, EngineError> {
        session::delete(&self.inner, session).await
    }

    pub async fn compact(&self, session: &SessionId) -> Result<(), EngineError> {
        session::run::start_compaction(&self.inner, session).await
    }

    pub async fn diff(&self, session: &SessionId) -> Result<Vec<FileDiff>, EngineError> {
        session::revert::diff(&self.inner, session).await
    }

    pub fn models(&self) -> Vec<ModelSpec> {
        self.inner.models()
    }

    pub async fn agents(&self, directory: &Path) -> Result<Vec<AgentDef>, EngineError> {
        let config = self.inner.config(directory).await?;
        Ok(config
            .agents
            .values()
            .filter(|agent| !agent.hidden)
            .cloned()
            .collect())
    }

    pub async fn skills(&self, directory: &Path) -> Result<Vec<Skill>, EngineError> {
        let config = self.inner.config(directory).await?;
        Ok(config.skills.values().cloned().collect())
    }

    pub async fn commands(&self, directory: &Path) -> Result<Vec<CommandInfo>, EngineError> {
        let config = self.inner.config(directory).await?;
        let mut list = session::commands::builtin_commands();
        list.extend(
            config
                .commands
                .values()
                .map(|command: &Command| CommandInfo {
                    name: command.name.clone(),
                    description: command.description.clone(),
                    builtin: false,
                }),
        );
        Ok(list)
    }

    pub async fn mcp_status(&self, directory: &Path) -> Result<StatusMap, EngineError> {
        let dir = self.inner.dir(directory).await?;
        Ok(dir.mcp.status())
    }

    pub fn reply_permission(&self, id: &PermissionId, reply: Reply) -> bool {
        self.inner
            .asks
            .reply_permission(&self.inner, id, reply, None)
    }

    pub fn reply_bound_permission(
        &self,
        id: &PermissionId,
        reply: Reply,
        input_hash: &str,
    ) -> bool {
        self.inner
            .asks
            .reply_permission(&self.inner, id, reply, Some(input_hash))
    }

    pub fn answer_question(&self, id: &QuestionId, answers: Option<Vec<Vec<String>>>) -> bool {
        self.inner.asks.answer_question(&self.inner, id, answers)
    }

    pub fn pending_permissions(&self) -> Vec<PermissionAsk> {
        self.inner.asks.pending_permissions()
    }

    pub fn pending_questions(&self) -> Vec<QuestionAsk> {
        self.inner.asks.pending_questions()
    }

    pub async fn shutdown(&self) {
        let inner = &self.inner;
        inner.closing.cancel();
        inner.runs.abort_all();
        inner.asks.cancel_all();
        let stopped = inner.jobs.shutdown();
        inner.close_dirs().await;
        let report = inner.tasks.shutdown_or_abort(SHUTDOWN_GRACE).await;
        let drained = report.is_drained();
        tracing::info!(background_jobs = stopped, drained, "engine shut down");
    }
}

async fn poll_generation(engine: Weak<Inner>, cancel: CancellationToken) {
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            () = tokio::time::sleep(GENERATION_POLL) => {}
        }
        let Some(inner) = engine.upgrade() else { break };
        inner.check_generation().await;
    }
}
