//! Brain: the organisation's revisioned, scoped memory.
//!
//! Producers append a [`BrainEvent`] to the durable outbox inside their own
//! transaction through the injected [`DynBrainSink`]
//! ([`sink::OutboxBrainSink`]). The capture consumer turns events into
//! facts; this crate holds the store those facts live in.
//!
//! The store is a set of `brain_*` tables ([`schema::BRAIN_SCHEMAS`],
//! registered by [`extension::BrainExtension`]) behind the repositories in
//! [`repository::BrainRepositories`]: declared plane rows (kinds, topics,
//! interests, workflow profiles, config documents), subjects and trigram
//! aliases, facts with their append-only revisions, the capture ledgers
//! (extractions, per-event results, failures, disputes, tombstones), and
//! the read side's recalls, outcomes and proposals, and the derived
//! indexes recall reads first: the working set, fact links, aliases and
//! the weighted search vector ([`index`]). A stored fact changes only
//! through [`repository::FactRepository::apply`], which writes the
//! revision row and refreshes the indexes on the same connection; the one
//! exception is [`repository::UsageRepository::set_rates`], which sets the
//! derived `usage_*` columns from the daily `brain_usage` job with no
//! revision. [`version`] names the pipeline version a fact was built under.
//!
//! The crate is built behind the facade's `brain` feature (in `full`, not
//! in `core`). Its schema requires the `pg_trgm` Postgres extension, which
//! the schema creates if absent.
//!
//! Errors are [`error::BrainError`]; repositories answer
//! `systemprompt_traits::RepositoryError`.
//!
//! [`BrainEvent`]: systemprompt_models::brain::BrainEvent
//! [`DynBrainSink`]: systemprompt_extension::brain::DynBrainSink
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod analyses;
mod assembly;
mod capture_ledger;
pub mod consumer;
pub mod contract;
pub mod defaults;
pub mod error;
pub mod extension;
pub mod handle;
pub mod index;
pub mod jobs;
pub mod mcp;
pub mod membership;
pub mod model;
pub mod models;
pub mod notice_visibility;
pub mod outcomes;
pub mod pipeline;
pub mod plane;
pub mod recall;
pub mod replay;
pub mod repository;
pub mod schema;
pub mod service;
pub mod sink;
pub mod version;

pub use contract::{BrainSeams, BrainSlot, BrainSlotBuilder};
pub use error::{BrainError, BrainResult};
pub use extension::BrainExtension;
pub use handle::{BrainHandle, BrainHandleParts, BrainHandleSlot};
pub use models::{
    CursorError, FactChange, FactCursor, FactFilter, FactPage, Inserted, NewFact, NewRecall,
};
pub use repository::{BrainRepositories, FactRepository};
pub use sink::OutboxBrainSink;
pub use version::{pipeline_inputs, pipeline_version};
