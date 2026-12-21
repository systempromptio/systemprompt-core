//! systemprompt.io command-line application.
//!
//! Implements the `systemprompt` binary: the command tree ([`admin`],
//! [`analytics`], [`build`], [`cloud`], [`core`], [`infrastructure`],
//! [`plugins`], [`web`]), output formatting, interactive prompts, and session
//! handling. [`run`] is the process entry point; [`run_with`] is the same for
//! an embedding binary that names its own build, which the health and probe
//! bodies report. [`CliConfig`] and the settings enums control verbosity,
//! color, and output format.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![forbid(unsafe_code)]
pub mod boot;
pub mod cli_settings;
pub mod commands;
pub mod context;
pub mod descriptor;
pub mod env_overrides;
pub mod environment;
pub mod interactive;
pub mod paths;
pub mod presentation;
pub mod runner;
pub mod session;
pub mod shared;

pub use cli_settings::{CliConfig, ColorMode, OutputFormat, VerbosityLevel};
pub use commands::{admin, analytics, build, cloud, core, infrastructure, plugins, web};
pub use context::CommandContext;
pub use env_overrides::{EnvOverrides, SessionEnv};
pub use interactive::{DialoguerPrompter, Prompter, ScriptedPrompter};
pub use runner::{args, run, run_with};
