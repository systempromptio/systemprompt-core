//! The owner's override of a `remote` role's agent, read from the one file
//! the instance's launcher writes for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_models::sessions::{AGENT_OVERRIDE_FILE, AgentOverrideSpec};

use crate::command::usage::UsageError;

const AGENT_OVERRIDE_FLAG: &str = "--agent-override-file";

pub fn read_agent_override(
    path: &Path,
    data_root: Option<&Path>,
) -> Result<AgentOverrideSpec, UsageError> {
    let refused = |expected: &'static str| UsageError::Invalid {
        flag: AGENT_OVERRIDE_FLAG,
        value: path.display().to_string(),
        expected,
    };
    let written = data_root.map(|root| root.join(AGENT_OVERRIDE_FILE));
    if written.as_deref() != Some(path) {
        return Err(refused("the agent override file of the run's data root"));
    }
    let unreadable = |source| UsageError::Unreadable {
        path: path.to_path_buf(),
        source,
    };
    if !std::fs::symlink_metadata(path)
        .map_err(unreadable)?
        .file_type()
        .is_file()
    {
        return Err(refused("a regular file"));
    }
    let bytes = std::fs::read(path).map_err(unreadable)?;
    AgentOverrideSpec::decode(&bytes).map_err(|_undecodable| refused("an agent override as JSON"))
}
