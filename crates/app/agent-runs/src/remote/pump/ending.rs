//! Why the pump stopped: the role ended its turn (`Stop::Release`) or the
//! session ended (`Stop::End`).
//!
//! How a `Remote` session ended: as its role said, or by the pump because the
//! role wrote past its bound or what it wrote could not be measured; the
//! session state each ending records, how the role is finished, and the
//! `RUN_ERROR` event that names why a session did not finish: the bound the
//! pump ended it for, or a role that failed, was refused its sandbox or ran
//! out of time, so a client following the log can say why it stopped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::agui::{AgUiEvent, RunErrorPayload};
use systemprompt_models::sessions::{RemoteRoleOutcome, SessionState};

use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::SessionId as EngineSessionId;

use super::super::launcher::RoleEnd;
use super::super::workspace::{SessionDirs, written_bytes};

const WROTE_TOO_MUCH: &str = "written_bytes_exceeded";
const WRITES_UNMEASURED: &str = "written_bytes_unmeasured";
const ROLE_FAILED: &str = "role_failed";
const ROLE_REFUSED: &str = "role_refused";
const ROLE_TIMED_OUT: &str = "role_timed_out";
const ROLE_NOT_REVOKED: &str = "role_not_revoked";

pub(super) enum Stop {
    End(Ending),
    Release(EngineSessionId),
}

pub(super) fn not_revoked() -> AgUiEvent {
    AgUiEvent::RunError {
        timestamp: chrono::Utc::now(),
        payload: RunErrorPayload {
            message: "the session's role credentials were not revoked when its turn ended"
                .to_owned(),
            code: Some(ROLE_NOT_REVOKED.to_owned()),
        },
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Ending {
    Role(RemoteRoleOutcome),
    WroteTooMuch,
    WritesUnmeasured,
}

impl Ending {
    pub(super) const fn state(self) -> SessionState {
        match self {
            Self::Role(outcome) => state_of(outcome),
            Self::WroteTooMuch | Self::WritesUnmeasured => SessionState::Failed,
        }
    }

    pub(super) const fn role_end(self) -> RoleEnd {
        match self {
            Self::Role(_) => RoleEnd::Exit,
            Self::WroteTooMuch | Self::WritesUnmeasured => RoleEnd::Kill,
        }
    }

    pub(super) fn record(self, limit_bytes: u64) -> Option<AgUiEvent> {
        let (message, code) = match self {
            Self::Role(RemoteRoleOutcome::Completed | RemoteRoleOutcome::Aborted) => return None,
            Self::Role(RemoteRoleOutcome::Failed) => (
                "the session's role ended before it finished".to_owned(),
                ROLE_FAILED,
            ),
            Self::Role(RemoteRoleOutcome::Refused) => (
                "the session's role refused to run outside its sandbox".to_owned(),
                ROLE_REFUSED,
            ),
            Self::Role(RemoteRoleOutcome::TimedOut) => (
                "the session's role did not answer in time".to_owned(),
                ROLE_TIMED_OUT,
            ),
            Self::WroteTooMuch => (
                format!(
                    "the role wrote more than {limit_bytes} bytes into its workspace and data root"
                ),
                WROTE_TOO_MUCH,
            ),
            Self::WritesUnmeasured => (
                "what the role wrote into its workspace and data root could not be measured"
                    .to_owned(),
                WRITES_UNMEASURED,
            ),
        };
        Some(AgUiEvent::RunError {
            timestamp: chrono::Utc::now(),
            payload: RunErrorPayload {
                message,
                code: Some(code.to_owned()),
            },
        })
    }
}

const fn state_of(outcome: RemoteRoleOutcome) -> SessionState {
    match outcome {
        RemoteRoleOutcome::Completed => SessionState::Completed,
        RemoteRoleOutcome::Aborted => SessionState::Cancelled,
        RemoteRoleOutcome::Failed | RemoteRoleOutcome::Refused | RemoteRoleOutcome::TimedOut => {
            SessionState::Failed
        },
    }
}

pub(super) async fn past_written_bound(
    context_id: &ContextId,
    dirs: &SessionDirs,
    limit: u64,
) -> Option<Ending> {
    match written_bytes(&[&dirs.workspace, &dirs.data]).await {
        Ok(written) if written > limit => {
            tracing::warn!(%context_id, written, limit, "a remote role wrote past its bound; the session is ended");
            Some(Ending::WroteTooMuch)
        },
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%context_id, %error, "what a remote role wrote could not be measured; the session is ended");
            Some(Ending::WritesUnmeasured)
        },
    }
}
