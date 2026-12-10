//! The control stream of a run: one JSON command per line, read while the run
//! is in progress.
//!
//! Under `--control` standard input carries [`ControlCommand`]s. `prompt`
//! starts a turn, or queues one behind the running turn; `steer` reaches the
//! running turn at its next step; `abort` stops the run; `revert` takes the
//! session back to one of its own prompts and is honoured only while the
//! session is idle; `reply` answers the permission request with that id, and
//! every request waits for one, and an allow that names the hash of the input
//! it was given for is refused when the held call's input hashes otherwise;
//! `answer` answers the held question request with that id (an empty list
//! dismisses it); `desk` answers the request a chat tool put on the desk;
//! `end` says nothing more is coming. A run
//! given a control feed stays open after its prompts until the feed ends, and
//! then finishes once the session is idle. Requests still waiting when the
//! feed ends, and those raised afterwards, are answered as in a run without
//! one. A line that does not decode ends the run as a usage error. The caller
//! decides when to send each command from the event stream it reads. A
//! Remote role reads with [`read_bound_controls`], which drops an unbound
//! allow.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod carry;
mod steer;

use std::io::{self, BufRead};

use serde::{Deserialize, Serialize};
use systemprompt_engine::run::Reply;
use systemprompt_identifiers::AgentName;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::sessions::DeskDecision;
use systemprompt_traits::OwnedTask;
use tokio::sync::mpsc;

use crate::command::exit::ExitStatus;

pub(crate) use carry::next;
pub(crate) use steer::Steered;
pub use steer::{steered_agent, steered_name, steered_resume_agent};

const READER: &str = "headless control";

/// The feed a run takes its [`ControlCommand`]s from. A feed that closes is
/// read as `end`.
pub type ControlFeed = mpsc::UnboundedReceiver<Result<ControlCommand, ControlError>>;

/// One instruction to a run in progress; on a line it is a JSON object whose
/// `do` names it, and a key it does not know is refused.
///
/// `revert` names the prompt to revert to by its position among the
/// session's own user messages, steering included, counted from 1: that
/// message and everything after it are removed. `reply` carries the engine's
/// own reply (`{"type":"once"}`, `{"type":"always"}`,
/// `{"type":"reject","feedback":"..."}`) and, optionally, the `input_hash`
/// of the input the reply was given for. A `steer` that names an `agent`
/// runs that message as it; when that message runs as the engine's `plan`
/// agent, its `resume_agent` is the agent the session continues as once the
/// person accepts the plan (absent: the engine picks the session's last other
/// agent, then the default). A steer that names no agent on a run that began
/// as `plan` runs as the session's remembered agent, so an accepted plan is
/// not planned again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum ControlCommand {
    Prompt {
        text: String,
    },
    Steer {
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        activate: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume_agent: Option<AgentName>,
    },
    Abort {},
    Revert {
        prompt: usize,
    },
    Reply {
        id: PermissionId,
        reply: Reply,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_hash: Option<String>,
    },
    Answer {
        id: QuestionId,
        answers: Vec<Vec<String>>,
    },
    Desk {
        id: String,
        decision: DeskDecision,
        #[serde(default)]
        text: String,
    },
    End {},
}

/// Why a control stream stopped a run.
#[derive(Debug, thiserror::Error)]
pub enum ControlError {
    #[error("line {line} of the control stream does not decode")]
    Undecodable {
        line: usize,
        #[source]
        source: serde_json::Error,
    },
    #[error("the control stream could not be read")]
    Unreadable(#[source] io::Error),
    #[error("the session has no user prompt number {prompt}")]
    NoSuchPrompt { prompt: usize },
}

pub(crate) enum Idle {
    Command(ControlCommand),
    Running,
    Closed,
}

impl ControlCommand {
    pub fn parse(line: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(line)
    }

    pub const fn is_unbound_allow(&self) -> bool {
        matches!(
            self,
            Self::Reply {
                reply: Reply::Once | Reply::Always,
                input_hash: None,
                ..
            }
        )
    }
}

impl ControlError {
    pub const fn status(&self) -> ExitStatus {
        match self {
            Self::Undecodable { .. } | Self::NoSuchPrompt { .. } => ExitStatus::Usage,
            Self::Unreadable(_) => ExitStatus::Internal,
        }
    }
}

pub fn read_controls<R>(input: R) -> (ControlFeed, OwnedTask<()>)
where
    R: BufRead + Send + 'static,
{
    let (sender, feed) = mpsc::unbounded_channel();
    let reader = OwnedTask::spawn_blocking(READER, move || forward(input, &sender, false));
    (feed, reader)
}

pub fn read_bound_controls<R>(input: R) -> (ControlFeed, OwnedTask<()>)
where
    R: BufRead + Send + 'static,
{
    let (sender, feed) = mpsc::unbounded_channel();
    let reader = OwnedTask::spawn_blocking(READER, move || forward(input, &sender, true));
    (feed, reader)
}

fn forward(
    input: impl BufRead,
    sender: &mpsc::UnboundedSender<Result<ControlCommand, ControlError>>,
    bound: bool,
) {
    for (index, line) in input.lines().enumerate() {
        let command = match line {
            Ok(line) if line.trim().is_empty() => continue,
            Ok(line) => ControlCommand::parse(&line).map_err(|source| ControlError::Undecodable {
                line: index + 1,
                source,
            }),
            Err(source) => Err(ControlError::Unreadable(source)),
        };
        if bound && command.as_ref().is_ok_and(ControlCommand::is_unbound_allow) {
            tracing::warn!(line = index + 1, "an allow names no input hash; refused");
            continue;
        }
        let last = matches!(command, Err(_) | Ok(ControlCommand::End {}));
        if sender.send(command).is_err() || last {
            return;
        }
    }
}
