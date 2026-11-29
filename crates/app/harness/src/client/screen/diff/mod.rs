//! The diff model: a unified diff parsed into files, hunks and numbered
//! lines, their added and removed counts, and the folding of long unchanged
//! runs a diff view collapses.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod model;
mod parse;

pub use model::{
    DiffLine, FilePatch, FileStatus, Hunk, LineKind, Patch, Segment, Stat, fold_unchanged,
};
