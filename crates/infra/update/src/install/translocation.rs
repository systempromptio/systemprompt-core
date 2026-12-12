//! The bundle a translocated macOS app was opened from.
//!
//! Gatekeeper runs a quarantined app that Finder did not move from a read-only
//! nullfs mount, `…/AppTranslocation/<uuid>/d/<name>.app`, whose source is the
//! bundle the user opened. An update replaces that source, often in a writable
//! folder such as Downloads; the replacement carries no quarantine, so macOS
//! stops translocating the app once it is relaunched.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

const TRANSLOCATION_DIR: &str = "AppTranslocation";
const MOUNTED_DIR: &str = "d";

pub fn original(running: &Path) -> Option<PathBuf> {
    let mount = mount_point(running)?;
    let out = crate::platform::command(OsStr::new("/sbin/mount"))
        .output()
        .map_err(|error| tracing::warn!(%error, "update: the mount table could not be read"))
        .ok()?;
    if !out.status.success() {
        tracing::warn!(status = %out.status, "update: the mount table could not be read");
        return None;
    }
    let original = original_in(&String::from_utf8_lossy(&out.stdout), mount);
    if original.is_none() {
        tracing::warn!(mount = %mount.display(), "update: no mount names the translocated bundle's source");
    }
    original
}

pub fn mount_point(running: &Path) -> Option<&Path> {
    let mounted = running.parent()?;
    if mounted.file_name()? != MOUNTED_DIR {
        return None;
    }
    let mount = mounted.parent()?;
    (mount.parent()?.file_name()? == TRANSLOCATION_DIR).then_some(mount)
}

pub fn original_in(table: &str, mount: &Path) -> Option<PathBuf> {
    let needle = format!(" on {} (", mount.display());
    table.lines().find_map(|line| {
        let (source, _) = line.split_once(&needle)?;
        let source = Path::new(source);
        source
            .extension()
            .is_some_and(|e| e == "app")
            .then(|| source.to_path_buf())
    })
}
