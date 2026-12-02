//! A plan's `plan.md` front, read and written in place with its body kept as it
//! is.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs;
use std::path::Path;

use systemprompt_routines::plans::{PlanFront, split_front};

const PLAN_FILE: &str = "plan.md";

/// Why a plan's front could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum PlanFileError {
    #[error("the plan file could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("the plan file has no frontmatter")]
    NoFront,
    #[error("the plan's frontmatter is not a plan")]
    Yaml(#[from] serde_yaml::Error),
}

pub fn read_plan_front(dir: &Path) -> Result<(PlanFront, String), PlanFileError> {
    let text = fs::read_to_string(dir.join(PLAN_FILE))?;
    let (front, body) = split_front(&text).ok_or(PlanFileError::NoFront)?;
    Ok((serde_yaml::from_str(front)?, body.to_owned()))
}

pub fn write_plan_front(dir: &Path, front: &PlanFront, body: &str) -> Result<(), PlanFileError> {
    let yaml = serde_yaml::to_string(front)?;
    let staged = dir.join("plan.md.next");
    fs::write(&staged, format!("---\n{yaml}---\n\n{body}"))?;
    fs::rename(&staged, dir.join(PLAN_FILE))?;
    Ok(())
}
