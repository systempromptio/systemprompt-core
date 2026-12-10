//! The argument lists of the headless commands.
//!
//! `run`, `remote`, `serve` and `login` each take named arguments only, as
//! `--name value` or `--name=value`; `--control` and `--stdin` are switches.
//! `run --mode sandboxed` is the launcher of a confined run: it takes
//! `--instance`, the preset and the ceiling's writable roots, is always
//! controlled, and reads the instance token as the first line of standard
//! input, as `remote` does. `runtime` is that launcher's confined runtime
//! and is started by it, never by a person.
//! `remote` takes `run`'s arguments but the permission ones, and is always
//! controlled; its `--resume` names the engine session a relaunch re-opens and
//! its `--agent-prompt-file` the text the run's agent takes as its own prompt,
//! and its `--agent-override-file` the owner's override of that agent, and
//! its `--engine-changes-file` the session's engine changes a re-launch is
//! handed.
//! `--effort` names the reasoning effort level every prompt of the run takes,
//! and `--approval` (`ask` or `allow`) the approval stance its session takes.
//! `--resume-agent` names the agent the session continues as once the person
//! accepts a plan, and matters only when `--agent` is the engine's `plan`
//! agent.
//! `--activate` (repeatable) names deferred tools (wildcard patterns) the
//! run's session loads from its first prompt on.
//! `--control` leaves every permission request to the control stream, so it is
//! refused beside `--permission-mode` and `--answers`. [`parse`] is pure;
//! [`RunArgs::load`] then reads the files a `run` names and checks its
//! workspace.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::time::Duration;

use systemprompt_device::view::KeyFingerprint;
use systemprompt_engine::environment::SandboxPreset;
use systemprompt_identifiers::engine::SessionId;
use systemprompt_models::ai::ApprovalStance;

use crate::command::permission::PermissionMode;
use crate::command::usage::UsageError;

mod commands;
use commands::{parse_login, parse_remote, parse_run, parse_serve};

const RUN: &str = "run";
const REMOTE: &str = "remote";
const SERVE: &str = "serve";
const LOGIN: &str = "login";
const RUNTIME: &str = "runtime";
const MODE: &str = "--mode";
const PRESET: &str = "--preset";
const CEILING_WRITE: &str = "--ceiling-write";
const PROMPT: &str = "--prompt";
const PROMPT_FILE: &str = "--prompt-file";
const WORKSPACE: &str = "--workspace";
const PERMISSION_MODE: &str = "--permission-mode";
const ANSWERS: &str = "--answers";
const MODEL: &str = "--model";
const AGENT: &str = "--agent";
const RESUME_AGENT: &str = "--resume-agent";
const EFFORT: &str = "--effort";
const APPROVAL: &str = "--approval";
const ACTIVATE: &str = "--activate";
const DATA_ROOT: &str = "--data-root";
const SYNC_TIMEOUT: &str = "--sync-timeout";
const TIMEOUT: &str = "--timeout";
const CONTROL: &str = "--control";
const STDIN: &str = "--stdin";
const INSTANCE: &str = "--instance";
const FINGERPRINT: &str = "--fingerprint";
const RESUME: &str = "--resume";
const AGENT_PROMPT_FILE: &str = "--agent-prompt-file";
const AGENT_OVERRIDE_FILE: &str = "--agent-override-file";
const ENGINE_CHANGES_FILE: &str = "--engine-changes-file";

const RUN_VALUED: [&str; 18] = [
    MODE,
    INSTANCE,
    PRESET,
    CEILING_WRITE,
    PROMPT,
    PROMPT_FILE,
    WORKSPACE,
    PERMISSION_MODE,
    ANSWERS,
    MODEL,
    AGENT,
    RESUME_AGENT,
    EFFORT,
    APPROVAL,
    ACTIVATE,
    DATA_ROOT,
    SYNC_TIMEOUT,
    TIMEOUT,
];
const RUN_SWITCHES: [&str; 1] = [CONTROL];
const REMOTE_VALUED: [&str; 17] = [
    INSTANCE,
    RESUME,
    AGENT_PROMPT_FILE,
    AGENT_OVERRIDE_FILE,
    ENGINE_CHANGES_FILE,
    PROMPT,
    PROMPT_FILE,
    WORKSPACE,
    MODEL,
    AGENT,
    RESUME_AGENT,
    EFFORT,
    APPROVAL,
    ACTIVATE,
    DATA_ROOT,
    SYNC_TIMEOUT,
    TIMEOUT,
];
const CONTROL_EXCLUDES: [&str; 2] = [PERMISSION_MODE, ANSWERS];
const SERVE_VALUED: [&str; 2] = [DATA_ROOT, SYNC_TIMEOUT];
const LOGIN_VALUED: [&str; 3] = [INSTANCE, FINGERPRINT, DATA_ROOT];
const LOGIN_SWITCHES: [&str; 1] = [STDIN];

/// A prompt given on the command line or in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptSource {
    Text(String),
    File(PathBuf),
}

/// The arguments of `run`, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArgs {
    pub prompts: Vec<PromptSource>,
    pub workspace: PathBuf,
    pub permission_mode: PermissionMode,
    pub answers: Option<PathBuf>,
    pub control: bool,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub resume_agent: Option<String>,
    pub effort: Option<String>,
    pub approval: Option<ApprovalStance>,
    pub activate: Vec<String>,
    pub data_root: Option<PathBuf>,
    pub sync_timeout: Duration,
    pub timeout: Option<Duration>,
}

/// The arguments of `remote`.
///
/// A controlled `run` and the instance it signs in to with the token the first
/// line of standard input carries, the engine session it re-opens when the
/// instance relaunches it, the file holding the prompt its agent runs in
/// place of its own, the file holding the owner's override of its agent
/// (read only when it is the override file of the run's data root), and the
/// file holding the session's engine changes a re-launch is handed (taken
/// only when it is the engine changes file of the run's data root).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteArgs {
    pub run: RunArgs,
    pub instance: String,
    pub resume: Option<SessionId>,
    pub agent_prompt: Option<PathBuf>,
    pub agent_override: Option<PathBuf>,
    pub engine_changes: Option<PathBuf>,
}

/// The arguments of `login`. The token is never an argument: it is read from
/// standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginArgs {
    pub instance: String,
    pub fingerprint: Option<KeyFingerprint>,
    pub data_root: Option<PathBuf>,
}

/// The arguments of `serve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServeArgs {
    pub data_root: Option<PathBuf>,
    pub sync_timeout: Duration,
}

/// The arguments of `run --mode sandboxed`: a controlled `run`, the instance
/// its runtime signs in to, the preset its policy starts from, and the roots
/// a widening may write under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxedArgs {
    pub run: RunArgs,
    pub instance: String,
    pub preset: SandboxPreset,
    pub ceiling_write: Vec<PathBuf>,
}

/// One headless command with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Run(Box<RunArgs>),
    Sandboxed(Box<SandboxedArgs>),
    Runtime,
    Remote(Box<RemoteArgs>),
    Serve(ServeArgs),
    Login(LoginArgs),
}

struct Given {
    flag: &'static str,
    value: Option<String>,
}

pub fn parse<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    match args.next().as_deref() {
        None => Err(UsageError::NoCommand),
        Some(RUN) => parse_run(collect(RUN, args, &RUN_VALUED, &RUN_SWITCHES)?),
        Some(REMOTE) => parse_remote(collect(REMOTE, args, &REMOTE_VALUED, &[])?),
        Some(SERVE) => parse_serve(&collect(SERVE, args, &SERVE_VALUED, &[])?),
        Some(LOGIN) => parse_login(&collect(LOGIN, args, &LOGIN_VALUED, &LOGIN_SWITCHES)?),
        Some(RUNTIME) => collect(RUNTIME, args, &[], &[]).map(|_none| Command::Runtime),
        Some(name) => Err(UsageError::UnknownCommand {
            name: name.to_owned(),
        }),
    }
}

fn known(flags: &[&'static str], name: &str) -> Option<&'static str> {
    flags.iter().copied().find(|flag| *flag == name)
}

fn collect(
    command: &'static str,
    mut args: impl Iterator<Item = String>,
    valued: &[&'static str],
    switches: &[&'static str],
) -> Result<Vec<Given>, UsageError> {
    let mut given = Vec::new();
    while let Some(argument) = args.next() {
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (argument.as_str(), None),
        };
        if let Some(flag) = known(valued, name) {
            let value = match inline {
                Some(value) => value,
                None => args.next().ok_or(UsageError::MissingValue { flag })?,
            };
            given.push(Given {
                flag,
                value: Some(value),
            });
        } else if let Some(flag) = known(switches, name) {
            if inline.is_some() {
                return Err(UsageError::UnexpectedValue { flag });
            }
            given.push(Given { flag, value: None });
        } else {
            return Err(UsageError::UnknownArgument { command, argument });
        }
    }
    Ok(given)
}

fn single(given: &[Given], flag: &'static str) -> Result<Option<String>, UsageError> {
    let mut values = given
        .iter()
        .filter(|entry| entry.flag == flag)
        .filter_map(|entry| entry.value.clone());
    let first = values.next();
    if values.next().is_some() {
        return Err(UsageError::Repeated { flag });
    }
    Ok(first)
}

fn required(
    given: &[Given],
    command: &'static str,
    flag: &'static str,
) -> Result<String, UsageError> {
    single(given, flag)?.ok_or(UsageError::Missing { command, flag })
}

fn seconds(given: &[Given], flag: &'static str) -> Result<Option<Duration>, UsageError> {
    let Some(value) = single(given, flag)? else {
        return Ok(None);
    };
    match value.parse::<u64>() {
        Ok(seconds) if seconds > 0 => Ok(Some(Duration::from_secs(seconds))),
        _ => Err(UsageError::Invalid {
            flag,
            value,
            expected: "a whole number of seconds above zero",
        }),
    }
}

fn has(given: &[Given], flag: &'static str) -> bool {
    given.iter().any(|entry| entry.flag == flag)
}
