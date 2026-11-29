//! One launch record on disk: a JSON file per context, written whole and
//! renamed into place under the context's own exclusive lock.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::environment::{
    ExecutionMode, InstanceSandboxCeiling, SandboxPolicy, WidenPolicyRequest,
};
use crate::store::SessionId;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContextId;

use super::LaunchRefused;

const RECORDS: &str = "records";

/// What the launcher holds for one confined session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchRecord {
    pub context_id: ContextId,
    pub mode: ExecutionMode,
    pub initial: SandboxPolicy,
    pub ceiling: InstanceSandboxCeiling,
    pub granted: Vec<WidenPolicyRequest>,
    pub session: Option<SessionId>,
}

fn paths(dir: &Path, context: &ContextId) -> Result<(PathBuf, PathBuf), LaunchRefused> {
    let name = context.as_str();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(LaunchRefused::Unknown {
            context: context.clone(),
        });
    }
    let records = dir.join(RECORDS);
    Ok((
        records.join(format!("{name}.json")),
        records.join(format!("{name}.lock")),
    ))
}

fn lock(path: &Path) -> Result<File, LaunchRefused> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(LaunchRefused::Store)?;
    file.lock().map_err(LaunchRefused::Store)?;
    Ok(file)
}

fn store(record: &Path, launch: &LaunchRecord) -> Result<(), LaunchRefused> {
    let text =
        serde_json::to_vec_pretty(launch).map_err(|error| LaunchRefused::Store(error.into()))?;
    let staged = record.with_extension("json.new");
    let mut file = File::create(&staged).map_err(LaunchRefused::Store)?;
    file.write_all(&text).map_err(LaunchRefused::Store)?;
    file.sync_all().map_err(LaunchRefused::Store)?;
    std::fs::rename(&staged, record).map_err(LaunchRefused::Store)
}

fn load(record: &Path, context: &ContextId) -> Result<LaunchRecord, LaunchRefused> {
    let text = match std::fs::read(record) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(LaunchRefused::Unknown {
                context: context.clone(),
            });
        },
        Err(error) => return Err(LaunchRefused::Store(error)),
    };
    let launch: LaunchRecord =
        serde_json::from_slice(&text).map_err(|source| LaunchRefused::Unreadable {
            context: context.clone(),
            source,
        })?;
    if &launch.context_id != context {
        return Err(LaunchRefused::OtherContext {
            context: context.clone(),
        });
    }
    Ok(launch)
}

pub(super) fn create(dir: &Path, launch: &LaunchRecord) -> Result<(), LaunchRefused> {
    std::fs::create_dir_all(dir.join(RECORDS)).map_err(LaunchRefused::Store)?;
    let (record, lock_path) = paths(dir, &launch.context_id)?;
    let held = lock(&lock_path)?;
    if record.exists() {
        return Err(LaunchRefused::Exists {
            context: launch.context_id.clone(),
        });
    }
    store(&record, launch)?;
    drop(held);
    Ok(())
}

pub(super) fn read(dir: &Path, context: &ContextId) -> Result<LaunchRecord, LaunchRefused> {
    let (record, lock_path) = paths(dir, context)?;
    let held = lock(&lock_path)?;
    let launch = load(&record, context);
    drop(held);
    launch
}

pub(super) fn update(
    dir: &Path,
    context: &ContextId,
    edit: impl FnOnce(&mut LaunchRecord) -> Result<(), LaunchRefused>,
) -> Result<LaunchRecord, LaunchRefused> {
    let (record, lock_path) = paths(dir, context)?;
    let held = lock(&lock_path)?;
    let mut launch = load(&record, context)?;
    edit(&mut launch)?;
    store(&record, &launch)?;
    drop(held);
    Ok(launch)
}
