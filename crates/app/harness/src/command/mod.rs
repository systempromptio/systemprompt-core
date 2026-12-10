//! The headless entry: `run`, `remote`, `serve` and `login`.
//!
//! One session run from the command line, the `remote` role the instance
//! starts for a `Remote` session, the `serve` role that keeps the composition
//! and its sync running without a window, and a non-interactive sign-in.
//!
//! [`run`] starts the same composition the window starts (accounts, the
//! session store, governance installed as the engine's Governor, the registered
//! extensions' engine halves, the live sync) without a window, waits for the
//! active instance to be applied, drives one session through its prompts and
//! writes every store change and engine event as one JSON line
//! ([`RunEvent`]) to the writer it is given. Permission requests are answered
//! by the [`PermissionMode`] and the scripted [`Answers`]; nothing waits for a
//! person. With `--control` the run is steered from its standard input, one
//! [`ControlCommand`] per line, and every permission request waits for its
//! `reply`. With `--mode sandboxed` the run is a launcher ([`run_sandboxed`]):
//! it keeps the session's authoritative record outside the sandbox, starts
//! the same program's `runtime` command confined ([`run_runtime`]), relays
//! between the two, records every widening the person approves, and
//! relaunches the runtime with it. [`login`] signs in with a personal access
//! token read from standard input and pins the manifest key the instance
//! serves.
//!
//! [`parse`] turns an argument list into a [`Command`], and [`execute`] is
//! the whole dispatch a binary calls: it returns the [`ExitStatus`] the
//! process ends with. The extensions' background services are not started: a
//! headless run reaches the instance only for sign-in, sync, model calls,
//! verdicts and governance events.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agent_override;
mod args;
mod compose;
mod control;
mod dispatch;
pub(crate) mod engine_changes;
pub(crate) mod engine_lineage;
pub(crate) mod engine_record;
mod event;
mod event_writer;
mod exit;
mod host;
mod login;
mod opening;
mod permission;
mod pump;
mod remote;
mod role_hook;
mod run;
mod runtime;
mod sandboxed;
mod serve;
mod session;
mod settings;
mod slot;
mod stop;
mod usage;

pub use agent_override::read_agent_override;
pub use args::{
    Command, LoginArgs, PromptSource, RemoteArgs, RunArgs, SandboxedArgs, ServeArgs, parse,
};
pub use compose::{Composition, StartupError};
pub(crate) use control::Steered;
pub use control::{
    ControlCommand, ControlError, ControlFeed, read_bound_controls, read_controls, steered_agent,
    steered_name, steered_resume_agent,
};
pub use dispatch::{Streams, execute};
pub use engine_changes::{
    RebuildError, handed_engine_changes, handed_recorded, read_engine_changes,
};
pub use event::{EventWriter, Feed, RunEvent};
pub use exit::ExitStatus;
pub use host::{DataRoot, HeadlessHost};
pub use login::{LoginFailure, LoginOutcome, LoginReport, LoginRequest, login, read_token};
pub use permission::{
    AnswerSource, Answers, Decider, PermissionMode, QuestionAnswers, UnusedAnswers, WaitingAsks,
};
pub use pump::{PUBLIC_ERROR_CHARS, TurnEnd, connection_status, public_error};
pub use remote::{RESTATE_AFTER, confinement, refuse, role_rules, run_remote};
pub use run::{DEFAULT_SYNC_TIMEOUT, RunReport, RunRequest, run, run_controlled, run_replied};
pub use runtime::{RuntimeLaunch, run_runtime};
pub use sandboxed::{RuntimeProgram, SandboxedRequest, bind_widening, ceiling, run_sandboxed};
pub use serve::{ServeEvent, serve};
pub use session::SessionProjection;
pub use settings::MemorySettings;
pub use slot::GovernorSlot;
pub use usage::{USAGE, UsageError};
