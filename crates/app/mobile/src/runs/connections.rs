//! [`Runs::session_connections`]: the state of the MCP connections one
//! run's agent reaches, as its role last reported them, read once from
//! `GET /sessions/{context_id}/connections`. A run whose role reported none
//! reads an empty list.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{ConnectionState, ConnectionStatus};

use super::Runs;
use crate::error::MobileError;
use crate::features;

#[uniffi::remote(Enum)]
pub enum ConnectionState {
    Connecting,
    Connected,
    Failed,
    Disabled,
    NeedsAuth,
}

#[uniffi::remote(Record)]
pub struct ConnectionStatus {
    pub server: String,
    pub state: ConnectionState,
    pub tools: Option<u32>,
    pub error: Option<String>,
}

#[uniffi::export]
impl Runs {
    pub async fn session_connections(
        &self,
        context_id: ContextId,
    ) -> Result<Vec<ConnectionStatus>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().session_connections(&context_id).await
        })
        .await
    }
}
