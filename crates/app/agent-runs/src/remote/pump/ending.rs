//! How a `Remote` session ended: as its role said, or by the pump because the
//! role wrote past its bound or what it wrote could not be measured; the
//! session state each ending records, how the role is finished, and the
//! `RUN_ERROR` event that names a bound the pump ended it for.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::agui::{AgUiEvent, RunErrorPayload};
use systemprompt_models::sessions::{RemoteRoleOutcome, SessionState};

use systemprompt_identifiers::ContextId;

use super::super::launcher::RoleEnd;
use super::super::workspace::{SessionDirs, written_bytes};

const WROTE_TOO_MUCH: &str = "written_bytes_exceeded";
const WRITES_UNMEASURED: &str = "written_bytes_unmeasured";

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
            Self::Role(_) => return None,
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
