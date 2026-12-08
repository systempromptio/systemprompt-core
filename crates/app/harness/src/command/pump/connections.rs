//! The `status` line of the session projection: the state of every MCP
//! connection the run's agent reaches, written whole at the start of a run
//! and after each change the engine reports.
//!
//! Only a writer of the session projection (the `remote` role) writes it; a
//! plain run's event stream carries no such line. A status the engine cannot
//! read is logged and skipped, never a reason to stop the run. A server the
//! run's agent is scoped away from (its `mcp_servers` filter) is left out.
//!
//! The line is stored by the instance and served to the owner, so a failed
//! connection's error goes out as [`public_error`] (no word naming a URL, at
//! most [`PUBLIC_ERROR_CHARS`] characters); the engine's full text goes only
//! to the role's own log.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write;

use systemprompt_engine::config::ToolFilter;
use systemprompt_engine::mcp::ServerStatus;
use systemprompt_engine::run::{Engine, PromptInput};
use systemprompt_engine::store::SessionId;
use systemprompt_models::sessions::{ConnectionState, ConnectionStatus, RemoteRoleLine};

use super::{Pump, PumpError};

pub const PUBLIC_ERROR_CHARS: usize = 200;

/// An MCP error as the owner may see it.
///
/// Every whitespace-separated word holding `://` dropped (an address can carry
/// credentials or internal hosts), the rest joined by single spaces and cut to
/// [`PUBLIC_ERROR_CHARS`] characters.
#[must_use]
pub fn public_error(text: &str) -> String {
    let kept: Vec<&str> = text
        .split_whitespace()
        .filter(|word| !word.contains("://"))
        .collect();
    kept.join(" ").chars().take(PUBLIC_ERROR_CHARS).collect()
}

#[must_use]
pub fn connection_status(server: &str, status: &ServerStatus) -> ConnectionStatus {
    let (state, tools, error) = match status {
        ServerStatus::Connecting => (ConnectionState::Connecting, None, None),
        ServerStatus::Connected { tools } => (
            ConnectionState::Connected,
            Some(u32::try_from(*tools).unwrap_or(u32::MAX)),
            None,
        ),
        ServerStatus::Failed { error } => {
            (ConnectionState::Failed, None, Some(public_error(error)))
        },
        ServerStatus::Disabled => (ConnectionState::Disabled, None, None),
        ServerStatus::NeedsAuth => (ConnectionState::NeedsAuth, None, None),
    };
    ConnectionStatus {
        server: server.to_owned(),
        state,
        tools,
        error,
    }
}

impl<W: Write + Send> Pump<'_, W> {
    pub(crate) async fn report_connections(&mut self) -> Result<(), PumpError> {
        self.connections_due = false;
        if !self.out.is_session() {
            return Ok(());
        }
        let statuses = match self.engine.mcp_status(&self.template.directory).await {
            Ok(statuses) => statuses,
            Err(error) => {
                tracing::warn!(session = %self.root, %error, "the MCP connection status could not be read");
                return Ok(());
            },
        };
        let scope = server_scope(self.engine, &self.template, &self.root).await;
        let connections = statuses
            .iter()
            .filter(|(server, _)| scope.as_ref().is_none_or(|scope| scope.permits(server)))
            .map(|(server, status)| {
                if let ServerStatus::Failed { error } = status {
                    tracing::warn!(session = %self.root, %server, %error, "an MCP connection failed");
                }
                connection_status(server, status)
            })
            .collect();
        self.out
            .emit_line(&RemoteRoleLine::Status { connections })
            .map_err(PumpError::Output)
    }

    pub(crate) async fn report_due_connections(&mut self) -> Result<(), PumpError> {
        if self.connections_due {
            self.report_connections().await?;
        }
        Ok(())
    }
}

async fn server_scope(
    engine: &Engine,
    template: &PromptInput,
    root: &SessionId,
) -> Option<ToolFilter> {
    let name = template.agent.as_deref()?;
    match engine.agents(&template.directory).await {
        Ok(agents) => agents
            .into_iter()
            .find(|agent| agent.name == name)
            .map(|agent| agent.mcp_servers),
        Err(error) => {
            tracing::warn!(session = %root, %error, "the run's agent could not be read; its connections are not scoped");
            None
        },
    }
}
