//! Each command from its given flags: `run`, `remote`, `serve` and `login`, and
//! a run's prompt loaded from where it was named.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_device::view::KeyFingerprint;

use systemprompt_engine::environment::SandboxPreset;
use systemprompt_identifiers::engine::SessionId;
use systemprompt_models::ai::{ApprovalStance, EffortLevel};

use super::{
    ACTIVATE, AGENT, AGENT_OVERRIDE_FILE, AGENT_PROMPT_FILE, ANSWERS, APPROVAL, CEILING_WRITE,
    CONTROL, CONTROL_EXCLUDES, Command, DATA_ROOT, EFFORT, ENGINE_CHANGES_FILE, FINGERPRINT, Given,
    INSTANCE, LOGIN, LoginArgs, MODE, MODEL, PERMISSION_MODE, PRESET, PROMPT, PROMPT_FILE,
    PromptSource, REMOTE, RESUME, RESUME_AGENT, RUN, RemoteArgs, RunArgs, STDIN, SYNC_TIMEOUT,
    SandboxedArgs, ServeArgs, TIMEOUT, WORKSPACE, has, required, seconds, single,
};
use crate::command::permission::{Answers, PermissionMode};
use crate::command::run::{DEFAULT_SYNC_TIMEOUT, RunRequest};
use crate::command::usage::UsageError;

const APPROVALS: &str = "ask or allow";

const SANDBOXED_ONLY: [&str; 3] = [INSTANCE, PRESET, CEILING_WRITE];
const MODES: &str =
    "unrestricted or sandboxed (a remote session runs only in the instance's remote role)";

// Why: `--mode sandboxed` makes the run a launcher, which leaves every
// permission request to the control stream; the flags only it takes are
// unknown to any other run.
pub(super) fn parse_run(given: Vec<Given>) -> Result<Command, UsageError> {
    let sandboxed = match single(&given, MODE)?.as_deref() {
        None | Some("unrestricted") => false,
        Some("sandboxed") => true,
        Some(other) => {
            return Err(UsageError::Invalid {
                flag: MODE,
                value: other.to_owned(),
                expected: MODES,
            });
        },
    };
    if !sandboxed {
        if let Some(flag) = SANDBOXED_ONLY.into_iter().find(|flag| has(&given, flag)) {
            return Err(UsageError::UnknownArgument {
                command: RUN,
                argument: flag.to_owned(),
            });
        }
        return parse_plain(given);
    }
    if let Some(other) = CONTROL_EXCLUDES
        .into_iter()
        .find(|other| has(&given, other))
    {
        return Err(UsageError::Conflict { flag: MODE, other });
    }
    let instance = required(&given, RUN, INSTANCE)?;
    let preset = match single(&given, PRESET)?.as_deref() {
        None | Some("workspace") => SandboxPreset::Workspace,
        Some("workspace_with_registries") => SandboxPreset::WorkspaceWithRegistries,
        Some(other) => {
            return Err(UsageError::Invalid {
                flag: PRESET,
                value: other.to_owned(),
                expected: "workspace or workspace_with_registries",
            });
        },
    };
    let ceiling_write = given
        .iter()
        .filter(|entry| entry.flag == CEILING_WRITE)
        .filter_map(|entry| entry.value.clone())
        .map(PathBuf::from)
        .collect();
    let plain = given
        .into_iter()
        .filter(|entry| !SANDBOXED_ONLY.contains(&entry.flag) && entry.flag != MODE)
        .collect();
    match parse_plain(plain)? {
        Command::Run(mut run) => {
            run.control = true;
            Ok(Command::Sandboxed(Box::new(SandboxedArgs {
                run: *run,
                instance,
                preset,
                ceiling_write,
            })))
        },
        other => Ok(other),
    }
}

fn parse_plain(given: Vec<Given>) -> Result<Command, UsageError> {
    let control = has(&given, CONTROL);
    if let Some(other) = CONTROL_EXCLUDES
        .into_iter()
        .find(|other| control && has(&given, other))
    {
        return Err(UsageError::Conflict {
            flag: CONTROL,
            other,
        });
    }
    let permission_mode = match single(&given, PERMISSION_MODE)? {
        None => PermissionMode::default(),
        Some(value) => PermissionMode::parse(&value).ok_or(UsageError::Invalid {
            flag: PERMISSION_MODE,
            value,
            expected: PermissionMode::NAMES,
        })?,
    };
    let workspace = PathBuf::from(required(&given, RUN, WORKSPACE)?);
    let args = RunArgs {
        workspace,
        permission_mode,
        answers: single(&given, ANSWERS)?.map(PathBuf::from),
        control,
        model: single(&given, MODEL)?,
        agent: single(&given, AGENT)?,
        resume_agent: single(&given, RESUME_AGENT)?,
        effort: single(&given, EFFORT)?,
        approval: approval(&given)?,
        activate: given
            .iter()
            .filter(|entry| entry.flag == ACTIVATE)
            .filter_map(|entry| entry.value.clone())
            .collect(),
        data_root: single(&given, DATA_ROOT)?.map(PathBuf::from),
        sync_timeout: seconds(&given, SYNC_TIMEOUT)?.unwrap_or(DEFAULT_SYNC_TIMEOUT),
        timeout: seconds(&given, TIMEOUT)?,
        prompts: given
            .into_iter()
            .filter_map(|entry| match (entry.flag, entry.value) {
                (PROMPT, Some(text)) => Some(PromptSource::Text(text)),
                (PROMPT_FILE, Some(path)) => Some(PromptSource::File(PathBuf::from(path))),
                _ => None,
            })
            .collect(),
    };
    if args.prompts.is_empty() {
        return Err(UsageError::Missing {
            command: RUN,
            flag: PROMPT,
        });
    }
    Ok(Command::Run(Box::new(args)))
}

fn approval(given: &[Given]) -> Result<Option<ApprovalStance>, UsageError> {
    single(given, APPROVAL)?
        .map(|value| {
            ApprovalStance::parse(&value).ok_or(UsageError::Invalid {
                flag: APPROVAL,
                value,
                expected: APPROVALS,
            })
        })
        .transpose()
}

pub(super) fn parse_remote(given: Vec<Given>) -> Result<Command, UsageError> {
    let instance = required(&given, REMOTE, INSTANCE)?;
    let resume = match single(&given, RESUME)? {
        None => None,
        Some(value) => Some(
            SessionId::parse(&value).map_err(|_invalid| UsageError::Invalid {
                flag: RESUME,
                value,
                expected: "an engine session id",
            })?,
        ),
    };
    let agent_prompt = single(&given, AGENT_PROMPT_FILE)?.map(PathBuf::from);
    let agent_override = single(&given, AGENT_OVERRIDE_FILE)?.map(PathBuf::from);
    let engine_changes = single(&given, ENGINE_CHANGES_FILE)?.map(PathBuf::from);
    let run = given
        .into_iter()
        .filter(|entry| {
            ![
                INSTANCE,
                RESUME,
                AGENT_PROMPT_FILE,
                AGENT_OVERRIDE_FILE,
                ENGINE_CHANGES_FILE,
            ]
            .contains(&entry.flag)
        })
        .collect();
    match parse_run(run)? {
        Command::Run(mut args) => {
            args.control = true;
            Ok(Command::Remote(Box::new(RemoteArgs {
                run: *args,
                instance,
                resume,
                agent_prompt,
                agent_override,
                engine_changes,
            })))
        },
        other => Ok(other),
    }
}

pub(super) fn parse_serve(given: &[Given]) -> Result<Command, UsageError> {
    Ok(Command::Serve(ServeArgs {
        data_root: single(given, DATA_ROOT)?.map(PathBuf::from),
        sync_timeout: seconds(given, SYNC_TIMEOUT)?.unwrap_or(DEFAULT_SYNC_TIMEOUT),
    }))
}

pub(super) fn parse_login(given: &[Given]) -> Result<Command, UsageError> {
    if !has(given, STDIN) {
        return Err(UsageError::Missing {
            command: LOGIN,
            flag: STDIN,
        });
    }
    Ok(Command::Login(LoginArgs {
        instance: required(given, LOGIN, INSTANCE)?,
        fingerprint: single(given, FINGERPRINT)?.map(KeyFingerprint::new),
        data_root: single(given, DATA_ROOT)?.map(PathBuf::from),
    }))
}

pub(super) fn read(path: &Path) -> Result<String, UsageError> {
    std::fs::read_to_string(path).map_err(|source| UsageError::Unreadable {
        path: path.to_path_buf(),
        source,
    })
}

impl RunArgs {
    pub fn load(self) -> Result<RunRequest, UsageError> {
        let workspace =
            std::path::absolute(&self.workspace).map_err(|source| UsageError::Unreadable {
                path: self.workspace.clone(),
                source,
            })?;
        if !workspace.is_dir() {
            return Err(UsageError::NotADirectory { path: workspace });
        }
        let answers = match &self.answers {
            None => Answers::default(),
            Some(path) => Answers::parse(&read(path)?).map_err(|source| UsageError::Answers {
                path: path.clone(),
                source,
            })?,
        };
        let prompts = self
            .prompts
            .into_iter()
            .map(|prompt| match prompt {
                PromptSource::Text(text) => Ok(text),
                PromptSource::File(path) => {
                    read(&path).map(|text| text.trim_end_matches(['\r', '\n']).to_owned())
                },
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(RunRequest {
            prompts,
            workspace,
            permission_mode: self.permission_mode,
            answers,
            model: self.model,
            agent: self.agent,
            resume_agent: self.resume_agent,
            effort: self.effort.map(EffortLevel::new),
            approval: self.approval,
            activate: self.activate,
            data_root: self.data_root,
            sync_timeout: self.sync_timeout,
            timeout: self.timeout,
            resume: None,
            release_on_idle: false,
            agent_prompt: None,
            agent_override: None,
            engine_changes: None,
        })
    }
}
