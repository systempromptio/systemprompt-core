//! The client state machines: one per feature slice of a phone or desktop
//! surface.
//!
//! Each machine owns its domain state, its streams and its races. A screen
//! renders the machine's [`State`](core::StateCell) and forwards actions; it
//! holds no domain state of its own. The machines report facts: no
//! formatting, grouping, sorting for display, field selection or layout
//! happens here. The state and action tables every surface is built from are
//! in this directory's `README.md`.
//!
//! The slices sit behind their own cargo features (`client-chat`,
//! `client-runs`, `client-approvals`, `client-inbox`, `client-documents`,
//! `client-preferences`, `client-brain`, `client-governance`). Sign-in, the
//! signed-in session, home, the agent registry ([`agents`]) and the shared
//! [`core`] are present with `client` alone, so a build that names one slice
//! links no other. The screen models
//! in [`screen`] that read no engine type are present with `client` too;
//! those built from the engine store's state need `composition`. The
//! instance ledger ([`instances`]) sits behind `client-instances`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod agents;
pub mod core;
#[cfg(any(
    feature = "client-chat",
    feature = "client-runs",
    feature = "client-approvals",
    feature = "client-inbox"
))]
pub mod home;
pub mod optimistic;
pub mod session;
pub mod sign_in;

#[cfg(feature = "client-approvals")]
pub mod approvals;
#[cfg(feature = "client-brain")]
pub mod brain;
#[cfg(feature = "client-chat")]
pub mod chat;
#[cfg(feature = "client-documents")]
pub mod documents;
#[cfg(feature = "client-governance")]
pub mod governance;
#[cfg(feature = "client-inbox")]
pub mod inbox;
#[cfg(feature = "client-instances")]
pub mod instances;
#[cfg(feature = "client-preferences")]
pub mod preferences;
#[cfg(feature = "client-runs")]
pub mod runs;
pub mod screen;
