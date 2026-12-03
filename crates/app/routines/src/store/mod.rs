//! The local store of routines and runs, and its sync with Governance.
//!
//! A pure state machine over [`StoredRoutines`]: local edits enqueue outbox
//! operations in the same write, a sync pass applies a remote page, sends the
//! outbox in order with `If-Match` revisions and settles each answer. The
//! caller does the HTTP and persists through a [`RoutineStorage`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod edits;
mod exchange;
mod file;
mod governed;
mod outbox;
mod records;
mod remote;
mod runs;
mod storage;
mod sync;
mod sync_send;
mod sync_settle;

pub use edits::{LocalEdit, apply_edit, take_plan};
pub use exchange::{SyncCall, SyncExchange, SyncReport, pull, push, sync_pass};
pub use file::{FileStorage, STORE_FILE};
pub use governed::GovernedSync;
pub use outbox::{NewOp, OutboxOp, enqueue};
pub use records::{
    DeviceOwner, EventCursor, RetryPending, RunPrompt, StoredRoutine, StoredRoutines, StoredRun,
    StoredRunOutput, SyncCursor,
};
pub use remote::{ChangesPage, ConflictBody, RemoteRow};
pub use runs::{
    AGAIN, FOLDER, RESTART, RunEnd, USER, ask_run, begin_run, end_run, run_agent, run_of_session,
    run_prompt, settle_runs,
};
pub use storage::{MemoryStorage, RoutineStorage};
pub use sync::{SyncDevice, SyncPass};
pub use sync_send::{PutRoutineBody, PutRunBody, SyncRequest};
pub use sync_settle::{SyncAnswer, SyncSent};

pub const ROUTINES_PATH: &str = "/api/dynwork/routines/v1";
pub const POLL_MS: i64 = 5 * 60_000;
pub const RETRY_MS: i64 = 30_000;
pub const PAGE: u32 = 200;
pub const LOGS: usize = 10;
