//! The `Remote` runtime's sandboxed half, wired at the composition root: the
//! launcher the agent-runs member's `Remote` handler starts roles with, and
//! the `headless` entry the launcher starts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod headless;
mod launcher;
mod member;
mod role;

pub use headless::{HEADLESS, HeadlessRole, headless};
pub use launcher::HeadlessRoleLauncher;
pub use member::RemoteRuntimeExtension;
pub use role::reference_role;
