//! Changes made here that Governance has not taken yet, in the order they were
//! made.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::StoredRoutines;
use crate::model::{OutboxOpId, RoutineId, RunId, SyncAccountId};

/// One waiting change: a routine to put, a removal, or a run summary to report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OutboxOp {
    Put {
        id: OutboxOpId,
        routine: RoutineId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<SyncAccountId>,
    },
    Delete {
        id: OutboxOpId,
        routine: RoutineId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<SyncAccountId>,
    },
    Run {
        id: OutboxOpId,
        routine: RoutineId,
        run: RunId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<SyncAccountId>,
    },
}

impl OutboxOp {
    pub const fn id(&self) -> &OutboxOpId {
        match self {
            Self::Put { id, .. } | Self::Delete { id, .. } | Self::Run { id, .. } => id,
        }
    }

    pub const fn routine(&self) -> &RoutineId {
        match self {
            Self::Put { routine, .. }
            | Self::Delete { routine, .. }
            | Self::Run { routine, .. } => routine,
        }
    }

    pub const fn account(&self) -> Option<&SyncAccountId> {
        match self {
            Self::Put { account, .. }
            | Self::Delete { account, .. }
            | Self::Run { account, .. } => account.as_ref(),
        }
    }

    pub(crate) const fn account_mut(&mut self) -> &mut Option<SyncAccountId> {
        match self {
            Self::Put { account, .. }
            | Self::Delete { account, .. }
            | Self::Run { account, .. } => account,
        }
    }

    pub const fn is_run(&self) -> bool {
        matches!(self, Self::Run { .. })
    }

    pub fn belongs_to(&self, account: &SyncAccountId) -> bool {
        self.account().is_none_or(|own| own == account)
    }
}

/// A change to add to the outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewOp {
    Put {
        routine: RoutineId,
    },
    Delete {
        routine: RoutineId,
        revision: Option<i64>,
    },
    Run {
        routine: RoutineId,
        run: RunId,
    },
}

pub fn enqueue(state: &mut StoredRoutines, op: NewOp, account: Option<SyncAccountId>) {
    let outbox = state.outbox.get_or_insert_with(Vec::new);
    let twin = |queued: &OutboxOp| match (&op, queued) {
        (NewOp::Put { routine }, OutboxOp::Put { routine: other, .. }) => routine == other,
        (NewOp::Run { run, .. }, OutboxOp::Run { run: other, .. }) => run == other,
        _ => false,
    };
    if outbox.iter().skip(1).any(twin) {
        return;
    }
    let id = OutboxOpId::fresh();
    outbox.push(match op {
        NewOp::Put { routine } => OutboxOp::Put {
            id,
            routine,
            account,
        },
        NewOp::Delete { routine, revision } => OutboxOp::Delete {
            id,
            routine,
            revision,
            account,
        },
        NewOp::Run { routine, run } => OutboxOp::Run {
            id,
            routine,
            run,
            account,
        },
    });
}
