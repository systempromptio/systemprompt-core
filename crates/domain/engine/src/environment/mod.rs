//! The execution environment: the one contract every effect a tool has on
//! the world goes through, and the sandbox policy a confining environment
//! enforces.
//!
//! The loop is given one [`ExecutionEnvironment`] per session. In
//! `Unrestricted` it is the host; in `Sandboxed` and `Remote` it performs
//! effects inside the platform's enforcing backend under one
//! [`SandboxPolicy`]. No tool knows which mode it is in: the mode is an
//! argument, not a fork. A tool that reaches the world another way is a gate
//! failure.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod contract;
mod error;
pub mod host;
mod policy;
pub mod sandbox;

pub use contract::{DirEntry, ExecutionEnvironment, FileKind, FileMetadata, ProcessSpec};
pub use error::{EnvironmentError, SandboxDenial};
pub use host::{HostEnvironment, SharedEnvironment};
pub use policy::{
    EnvironmentPolicy, Exceeds, InstanceSandboxCeiling, NetworkPolicy, ProcessLimits, ReadScope,
    SandboxPolicy, SandboxPreset,
};
pub use sandbox::{ConfinedProcess, SandboxEnvironment};
pub use systemprompt_models::sessions::{
    AbsolutePath, ExecutionMode, ModeAvailability, ModeUnavailable, NetworkDestination,
    NotAbsolute, PathAccess, PolicyWidening,
};
