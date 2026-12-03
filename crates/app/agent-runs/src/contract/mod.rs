//! [`RunOriginSlot`]: the contribution point through which a member declares a
//! run origin, and [`RunOrigins`], the admitted set built from it.
//!
//! Core executes every run and owns every credential. A member does not run a
//! claim loop of its own: it declares an origin with
//! `c.slot::<RunOriginSlot>().origin(decl)` (or `origin_with_hooks`, adding a
//! factory for its [`RunHooks`]), and the agent-runs runner service starts one
//! claim loop per declared origin with that origin's concurrency. The builder
//! stores and runs nothing; admission drops a disabled member's builder, so
//! [`RunOrigins`] holds only admitted members' origins. The `agent_runs`
//! member opens the slot with `a2a`, so the built value is present whenever
//! that member is admitted; without its core owner the slot is not built.
//!
//! A run is queued only with an [`AdmittedOrigin`], which only
//! [`RunOrigins::admit`] constructs, so an undeclared origin (whose run would
//! sit queued forever) cannot be queued.
//!
//! Hooks run around the run core executes: `before_run` after the run
//! directory exists and before any credential is issued (it may return a
//! workspace, which must sit under the run directory), `after_run` once the
//! row is finished, with the finished row. Hooks receive the run's id, row,
//! request and layout; never its credentials, the runtime configuration,
//! signing keys or the claim's lease. A hooks factory is built when the runner
//! service is, scoped to its owner's admitted standing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod decl;
mod hooks;
mod origins;
mod slot;

pub use decl::{DEFAULT_HOOK_TIMEOUT, DEFAULT_RUN_CONCURRENCY, RunOriginDecl};
pub use hooks::{AfterRun, BeforeRun, RunHookError, RunHooks, SharedRunHooks};
pub use origins::{AdmittedOrigin, OriginRuntime, RunOrigins};
pub use slot::{RunOriginSlot, RunOriginSlotBuilder};

const SLOT: &str = "agent_run_origins";
