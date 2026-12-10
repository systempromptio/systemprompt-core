//! The agent engine: sessions, the run loop, tools, permissions, compaction and
//! subagents, governed by construction.
//!
//! An [`Engine`] is built with a [`Governor`]. The Governor is the only source
//! of models, authorises every model call, and gives its verdict before every
//! tool runs; without models on offer a prompt fails with
//! [`ErrorKind::NotSignedIn`]. An [`extension`] adds tools, prompt sections,
//! agents, commands and MCP servers and takes part in governed calls, only
//! while the Governor's enablement admits it; the `question` tool is one
//! ([`question::extension`]), as are the plan tool ([`plan::extension`]), the
//! todo and artifact tools ([`todo::extension`], [`artifact::extension`]),
//! which write through [`StoreTodos`] and [`StoreArtifacts`] over the engine's
//! store. The engine meets every other engine crate here: configuration
//! (agents, rules, skills, commands, instructions), the session store, the
//! model clients, the tools, MCP servers, workspace snapshots, language servers
//! and the prompt texts.
//!
//! [`Engine::start`] starts a session in an execution mode: refused with its
//! reason where the mode is unavailable; `Sandboxed` only in a process its
//! launcher confined with the session's policy ([`Engine::confine`]),
//! `Remote` never locally; and placed in its own working copy when another
//! session already writes in the repository. The authority on a confined
//! session's policy is its launcher's record ([`launcher::Launcher`]), never
//! the confined engine's own store.
//!
//! The shell drives sessions through [`Engine`]'s methods, listens to
//! [`Engine::subscribe`] for run status, permission requests, questions and
//! failures, and renders messages and parts from the store's own change feed.
//! Every task the engine starts belongs to one task set that
//! [`Engine::shutdown`] drains.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod artifact;
mod db;
mod denied;
mod directory;
mod engine;
mod engine_load;
mod error;
mod events;
/// The extension contract: what an extension adds to sessions and how a set
/// of them resolves under an instance's enablement.
pub mod extension;
mod generation;
mod governed;
mod governor;
mod inner;
pub mod launcher;
mod load;
mod options;
pub mod plan;
/// Publishing a local session's log to the instance: the journal that buffers
/// it and the uploader that drains it.
pub mod publish;
pub mod question;
mod session;
mod start;
pub mod todo;
mod tools;

pub use crate::llm::{Endpoint, Usage};
pub use engine::Engine;
pub use error::{EngineError, ErrorKind};
pub use events::{EngineEvent, PermissionAsk, Reply, RunStatus, SessionFailure};
pub use extension::{
    CallAugmenter, EnabledExtensions, EngineExtension, ExtensionMetadata, ExtensionSet,
    ExtensionTool, GovernorObserver, ResolveError, ResponseHead, Review, ToolReviewer,
};
pub use governor::{
    Answer, GovernError, Governor, McpSpec, ModelCall, Purpose, ResponseAction, SessionEvent,
    ToolCall, ToolOutcome, UserPrompt, Verdict,
};
pub use load::{LoadFailed, SessionLoader};
pub use options::EngineOptions;
pub use session::meta::{
    approval as session_approval, effort as session_effort, resume_agent as session_resume_agent,
};
pub use session::{Admitted, CommandInput, CommandOutcome, PromptInput};
pub use start::{
    ConfinementRefused, ProcessConfinement, RecordError, SandboxSettings, SessionStart,
};
pub use systemprompt_identifiers::ExtensionId;
pub use systemprompt_identifiers::engine::{CallId, PermissionId, QuestionId};
pub use systemprompt_models::sessions::SessionIsolation;
pub use tools::hooks::{StoreArtifacts, StoreTodos};
pub use tools::widen::SANDBOX_WIDEN;
