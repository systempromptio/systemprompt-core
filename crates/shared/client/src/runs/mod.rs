//! Runs: the caller's sessions in every mode, and the schedules that start
//! `Remote` sessions.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod schedules;
mod sessions;

pub(crate) use sessions::served;
