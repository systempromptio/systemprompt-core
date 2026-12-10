//! [`DeviceSessionError`]: why a host's session could not be published.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use systemprompt_device::accounts::AccountsError;
use systemprompt_device::client::ClientError;
use systemprompt_device::control::ControlCursorError;
use systemprompt_engine::run::EngineError;
use systemprompt_engine::run::publish::PublishError;

#[derive(Debug, thiserror::Error)]
pub enum DeviceSessionError {
    #[error("the account could not be read: {0}")]
    Accounts(#[from] AccountsError),
    #[error("the instance could not say whether it admits device sessions: {0}")]
    Instance(#[from] ClientError),
    #[error(transparent)]
    Journal(#[from] PublishError),
    #[error(transparent)]
    Cursor(#[from] ControlCursorError),
    #[error("the session's record id at {} could not be read or written: {source}", .path.display())]
    RecordId {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the session's record could not be opened: {0}")]
    Opening(#[from] serde_json::Error),
    #[error("the session could not be loaded from its record: {0}")]
    Load(#[source] EngineError),
}
