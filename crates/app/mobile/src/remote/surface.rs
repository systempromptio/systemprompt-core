//! What the remote control reports to the app: its snapshot, its faults and
//! the listener told of every change.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::{PartId, PermissionId, QuestionId, SessionId};

use super::connection::RemotePhase;
use super::link::{LinkFault, RemoteRefusal};
use crate::model::PairedRow;

// Why: the engine's ids cross the binding as named strings, validated again
// when the app hands one back, as `features::ids` does for the server's.
macro_rules! engine_identifier {
    ($($id:ident),+ $(,)?) => {
        $(
            uniffi::custom_type!($id, String, {
                remote,
                try_lift: |value| Ok($id::parse(&value)?),
                lower: |id| id.as_str().to_owned(),
            });
        )+
    };
}

engine_identifier!(PartId, PermissionId, QuestionId, SessionId);

/// What the phone shows of its paired desktop.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RemoteSnapshot {
    pub phase: RemotePhase,
    pub desktop: String,
    pub sessions: Vec<PairedRow>,
}

/// Why a remote action failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum RemoteFault {
    #[error("no desktop is paired")]
    NotPaired,
    #[error("the desktop refused")]
    Refused { reason: RemoteRefusal },
    #[error("the link failed")]
    Link { fault: LinkFault },
    #[error("the runtime is gone")]
    Internal,
}

impl From<LinkFault> for RemoteFault {
    fn from(fault: LinkFault) -> Self {
        Self::Link { fault }
    }
}

/// Told every change of the remote state.
#[uniffi::export(with_foreign)]
pub trait RemoteListener: Send + Sync {
    fn changed(&self, state: RemoteSnapshot);
}
