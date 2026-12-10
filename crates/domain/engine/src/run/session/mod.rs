//! Sessions: admission of prompts, the run loop, history mapping, compaction,
//! titles and revert.
//!
//! One run per session at a time. A prompt sent while a run is going is held in
//! the session's inbox and either delivered as a steer at the next step
//! boundary or queued until the run is idle, as the sender chose.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub(crate) mod admit;
pub(crate) mod attachments;
pub(crate) mod commands;
pub(crate) mod compaction;
pub(crate) mod history;
pub(crate) mod inbox;
pub(crate) mod job_notice;
pub(crate) mod meta;
pub(crate) mod model_call;
pub(crate) mod plan;
mod prepare;
pub(crate) mod revert;
pub(crate) mod run;
pub(crate) mod runs;
pub(crate) mod scope;
pub(crate) mod step;
pub(crate) mod stream;
pub(crate) mod subtask;
pub(crate) mod system;
pub(crate) mod title;
mod user_content;

use crate::store::{MessageId, SessionId, StoreError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use systemprompt_models::session::run::{ApprovalStance, AttachmentInput, Delivery, EffortLevel};
use systemprompt_models::session::{FormSubmission, JsonMap, NewSession, PartBody, Session};

pub(crate) use runs::{Admit, Runs};

use crate::run::error::EngineError;
use crate::run::governor::SessionEvent;
use crate::run::inner::{Inner, project_name};
use crate::run::start::record as start_record;

/// A user prompt.
///
/// Agent and model fall back to the session's, then the
/// configuration's; a model then falls back to the instance's default when it
/// is on offer, and only then to the first model on offer. `resume_agent` is
/// the agent a session planning from this prompt on goes back to once its plan
/// is accepted; it is read only when the prompt runs as the plan agent, and
/// `None` keeps the session's. `form` is a
/// submitted form artifact's values, stored on the user message as their own
/// part; `effort` the reasoning effort level the session takes from this prompt
/// on (the provider's default for `EffortLevel::DEFAULT`), `None` keeping the
/// session's; `approval` how the session answers a tool call its rules would
/// ask about from this prompt on (`Allow` goes ahead without asking; a deny
/// rule still denies), `None` keeping the session's. `activate` names tools
/// (wildcard patterns) the agent defers that the session loads from this prompt
/// on, such as those of the view a chat was opened from; the session keeps
/// them, so later prompts need not repeat them.
#[derive(Debug, Clone, PartialEq)]
pub struct PromptInput {
    pub session_id: SessionId,
    pub directory: PathBuf,
    pub text: String,
    pub attachments: Vec<AttachmentInput>,
    pub agent: Option<String>,
    pub resume_agent: Option<String>,
    pub model: Option<String>,
    pub delivery: Delivery,
    pub form: Option<FormSubmission>,
    pub effort: Option<EffortLevel>,
    pub approval: Option<ApprovalStance>,
    pub activate: Vec<String>,
}

/// What became of a prompt.
///
/// `Started` when the session was idle, so the message is stored and a run
/// started; `Steered` when it is held for the next step boundary of the running
/// turn; `Queued` when it is held until the running turn ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admitted {
    Started { message_id: MessageId },
    Steered,
    Queued,
}

/// A slash command typed in a session, without its leading slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandInput {
    pub session_id: SessionId,
    pub directory: PathBuf,
    pub name: String,
    pub arguments: String,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub delivery: Delivery,
}

/// What a slash command did.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandOutcome {
    Prompted(Admitted),
    Compacting,
    Reverted(Box<Session>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Admission {
    pub(crate) agent: String,
    pub(crate) model: String,
    pub(crate) parts: Vec<PartBody>,
    pub(crate) text: String,
    pub(crate) system: bool,
    pub(crate) delivery: Delivery,
    pub(crate) directory: PathBuf,
}

pub(crate) async fn create(
    inner: &Inner,
    directory: &Path,
    parent: Option<SessionId>,
    title: Option<String>,
    agent: Option<String>,
) -> Result<Session, EngineError> {
    insert(inner, directory, parent, (title, agent), JsonMap::new()).await
}

// Why: Creates a root session whose start record `decide` chooses from every
// live root session, in the store write transaction that creates it.
pub(crate) async fn create_placed<T>(
    inner: &Inner,
    directory: &Path,
    decide: impl FnOnce(&[Session]) -> Result<(JsonMap, T), EngineError> + Send + 'static,
) -> Result<(Session, T), EngineError>
where
    T: Send + 'static,
{
    let config = inner.config(directory).await?;
    let root = config.worktree.root.clone();
    let name = project_name(&root);
    let project = inner
        .db
        .run(move |store| store.ensure_project(&root, &name))
        .await?;
    let new = NewSession::new(project.id, directory);
    let created = inner
        .db
        .run(move |store| store.create_root_session_with(new, decide))
        .await?;
    let (session, decided) = created?;
    inner.governed.session_event(&SessionEvent::Created {
        session_id: session.id.clone(),
        parent_id: None,
        directory: session.directory.clone(),
    });
    tracing::debug!(session = %session.id, directory = %session.directory.display(), "session started");
    Ok((session, decided))
}

// Why: a child copies its parent's mode, sandbox record, isolation and
// approval stance in the operation that creates it, so it is confined and asks
// exactly as its parent.
async fn insert(
    inner: &Inner,
    directory: &Path,
    parent: Option<SessionId>,
    (title, agent): (Option<String>, Option<String>),
    mut metadata: JsonMap,
) -> Result<Session, EngineError> {
    let config = inner.config(directory).await?;
    let root = config.worktree.root.clone();
    let name = project_name(&root);
    let project = inner
        .db
        .run(move |store| store.ensure_project(&root, &name))
        .await?;
    let mut new = NewSession::new(project.id, directory);
    if let Some(parent) = &parent {
        let record = inner.session(parent).await?;
        let inherited = start_record::inherited(&record)?;
        metadata.extend(inherited);
        meta::inherit_approval(&record, &mut metadata);
        let rules = inner.session_rules(parent).await?;
        if !rules.is_empty() {
            new.permission = Some(serde_json::to_value(&rules).map_err(StoreError::from)?);
        }
    }
    new.parent_id = parent;
    new.title = title.unwrap_or_default();
    new.agent = agent;
    new.metadata = metadata;
    let session = inner.db.run(move |store| store.create_session(new)).await?;
    inner.governed.session_event(&SessionEvent::Created {
        session_id: session.id.clone(),
        parent_id: session.parent_id.clone(),
        directory: session.directory.clone(),
    });
    tracing::debug!(
        session = %session.id,
        directory = %session.directory.display(),
        "session created"
    );
    Ok(session)
}

pub(crate) async fn delete(inner: &Arc<Inner>, id: &SessionId) -> Result<bool, EngineError> {
    let mut tree = vec![id.clone()];
    let mut index = 0;
    while let Some(current) = tree.get(index).cloned() {
        let children = inner
            .db
            .run(move |store| store.child_sessions(&current))
            .await?;
        tree.extend(children.into_iter().map(|child| child.id));
        index += 1;
    }
    for session in &tree {
        inner.runs.abort(session);
        let killed = inner.jobs.kill_all(session);
        if killed > 0 {
            tracing::debug!(session = %session, killed, "background jobs stopped");
        }
        inner.asks.cancel_session(inner, session);
        inner.forget_session(session);
    }
    let key = id.clone();
    let removed = inner
        .db
        .run(move |store| store.delete_session(&key))
        .await?;
    if removed {
        for session in tree {
            inner.governed.session_event(&SessionEvent::Deleted {
                session_id: session,
            });
        }
    }
    Ok(removed)
}
