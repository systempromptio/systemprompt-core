//! Boot-time probe for a shared storage root.
//!
//! Each replica writes a marker file named after its instance id under
//! `<root>/.systemprompt/instances/`, reads it back, and lists the markers
//! left by its siblings. A root that is really shared shows sibling markers;
//! a root that only looks shared shows none.
//!
//! Several processes of one instance (the server and its agents) can probe at
//! once, so each writes a uniquely named `.probe-` temporary file, reads that
//! back, and renames it over the instance's marker. Temporary files are never
//! reported as siblings and are removed when a step fails.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_identifiers::InstanceId;
use systemprompt_traits::FileStorageError;
use tokio::fs;

const MARKER_DIR: &str = ".systemprompt/instances";
const PROBE_PREFIX: &str = ".probe-";

/// What the shared-mount probe observed for this replica's storage root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedMountReport {
    pub instances: Vec<String>,
    pub write_read_ok: bool,
}

impl SharedMountReport {
    #[must_use]
    pub const fn has_siblings(&self) -> bool {
        !self.instances.is_empty()
    }
}

pub async fn probe_shared_mount(
    root: &Path,
    instance_id: &InstanceId,
) -> Result<SharedMountReport, FileStorageError> {
    let marker_dir = root.join(MARKER_DIR);
    fs::create_dir_all(&marker_dir).await?;

    let marker = marker_dir.join(instance_id.as_str());
    let probe = marker_dir.join(format!(
        "{PROBE_PREFIX}{}-{}-{}",
        instance_id.as_str(),
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let body = chrono::Utc::now().to_rfc3339();
    let write_read_ok = match write_and_publish(&probe, &marker, &body).await {
        Ok(ok) => ok,
        Err(error) => {
            // Why: discard-ok: best-effort cleanup; the probe error is what is returned
            let _removed = fs::remove_file(&probe).await;
            return Err(error.into());
        },
    };

    let mut instances = Vec::new();
    let mut entries = fs::read_dir(&marker_dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == instance_id.as_str() || name.starts_with(PROBE_PREFIX) {
            continue;
        }
        instances.push(name);
    }
    instances.sort_unstable();

    Ok(SharedMountReport {
        instances,
        write_read_ok,
    })
}

async fn write_and_publish(probe: &Path, marker: &Path, body: &str) -> std::io::Result<bool> {
    fs::write(probe, body.as_bytes()).await?;
    let read_back = fs::read_to_string(probe).await?;
    fs::rename(probe, marker).await?;
    Ok(read_back == body)
}
