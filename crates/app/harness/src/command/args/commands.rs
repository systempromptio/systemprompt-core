//! Each command from its given flags: `run`, `remote`, `serve` and `login`, and
//! a run's prompt loaded from where it was named.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_device::view::KeyFingerprint;

use super::{
    AGENT, ANSWERS, CONTROL, CONTROL_EXCLUDES, Command, DATA_ROOT, FINGERPRINT, Given, INSTANCE,
    LOGIN, LoginArgs, MODEL, PERMISSION_MODE, PROMPT, PROMPT_FILE, PromptSource, REMOTE, RUN,
    RemoteArgs, RunArgs, STDIN, SYNC_TIMEOUT, ServeArgs, TIMEOUT, WORKSPACE, has, required,
    seconds, single,
};
use crate::command::permission::{Answers, PermissionMode};
use crate::command::run::{DEFAULT_SYNC_TIMEOUT, RunRequest};
use crate::command::usage::UsageError;

pub(super) fn parse_run(given: Vec<Given>) -> Result<Command, UsageError> {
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

pub(super) fn parse_remote(given: Vec<Given>) -> Result<Command, UsageError> {
    let instance = required(&given, REMOTE, INSTANCE)?;
    let run = given
        .into_iter()
        .filter(|entry| entry.flag != INSTANCE)
        .collect();
    match parse_run(run)? {
        Command::Run(mut args) => {
            args.control = true;
            Ok(Command::Remote(Box::new(RemoteArgs {
                run: *args,
                instance,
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
            data_root: self.data_root,
            sync_timeout: self.sync_timeout,
            timeout: self.timeout,
        })
    }
}
