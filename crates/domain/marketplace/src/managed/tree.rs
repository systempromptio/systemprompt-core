//! Bounded authoring-tree capture. Imported files are never executed.
//!
//! A skill is captured without its dev-only files: the default excludes plus
//! the authoring tree's own `.systempromptignore` (see [`crate::dev_files`]),
//! so they count against no limit and never enter a revision.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use super::error::invalid;
use super::{AssetDigest, AssetFile, FileEntry, ManagedError, Result, RevisionFiles};
use crate::dev_files::DevFileFilter;
use serde::Serialize;
use systemprompt_identifiers::SkillId;
use systemprompt_manifest::DiskSkillConfig;
use systemprompt_models::bridge::host::HostCatalog;
use systemprompt_models::managed::validate_key;

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct CapturedSkills {
    pub(super) skills: BTreeMap<SkillId, RevisionFiles>,
    pub(super) tree_digest: AssetDigest,
}

impl CapturedSkills {
    pub const fn skills(&self) -> &BTreeMap<SkillId, RevisionFiles> {
        &self.skills
    }
    pub const fn tree_digest(&self) -> &AssetDigest {
        &self.tree_digest
    }
}

pub fn capture_skills(
    services_root: &Path,
    skill_ids: &[SkillId],
    hosts: &HostCatalog,
) -> Result<CapturedSkills> {
    let captured = capture_once(services_root, skill_ids, hosts)?;
    if capture_once(services_root, skill_ids, hosts)?.tree_digest != captured.tree_digest {
        return Err(invalid(
            "Authoring tree changed during capture; retry from a stable tree",
        ));
    }
    Ok(captured)
}

#[derive(Default)]
struct CaptureBudget {
    bytes: usize,
    files: usize,
}

fn capture_once(
    services_root: &Path,
    skill_ids: &[SkillId],
    hosts: &HostCatalog,
) -> Result<CapturedSkills> {
    if skill_ids.is_empty() || skill_ids.len() > 100 {
        return Err(invalid("Expected 1–100 skill IDs"));
    }
    let services_root = crate::inventory::catalog::resolve_services_root(services_root)?;
    let root = services_root.join("skills");
    reject_link(&root)?;
    let dev_files = DevFileFilter::load(&services_root)
        .map_err(|error| super::error::invalid_input("dev-file filter", error))?;
    let mut skills = BTreeMap::new();
    let mut manifests = BTreeMap::new();
    let mut budget = CaptureBudget::default();
    for id in skill_ids {
        let key = id.as_str();
        validate_key(key)?;
        if key.contains('/') || key == "." || key == ".." || skills.contains_key(key) {
            return Err(invalid("Invalid or duplicate skill ID"));
        }
        let path = root.join(key);
        let mut files = RevisionFiles::default();
        let mut walk = Walk {
            files: &mut files,
            budget: &mut budget,
            dev_files: Some(&dev_files),
        };
        capture_directory(&path, &path, &mut walk)?;
        validate_skill(id, &files, hosts)?;
        manifests.insert(id.clone(), file_manifest(&files));
        skills.insert(id.clone(), files);
    }
    Ok(CapturedSkills {
        tree_digest: AssetDigest::of(&serde_jcs::to_vec(&manifests)?),
        skills,
    })
}

fn validate_skill(id: &SkillId, files: &RevisionFiles, hosts: &HostCatalog) -> Result<()> {
    files.validate()?;
    let config = files
        .0
        .get("config.yaml")
        .ok_or_else(|| invalid("Skill configuration is missing"))?;
    let config: DiskSkillConfig = serde_yaml::from_slice(&config.bytes)
        .map_err(|_error| invalid("Skill configuration is invalid"))?;
    if config
        .id
        .as_ref()
        .is_some_and(|declared| declared.as_str() != id.as_str())
    {
        return Err(invalid("Skill ID does not match its authoring directory"));
    }
    if let Err(source) = config.validate_hosts(hosts) {
        return Err(ManagedError::SkillHosts { source });
    }
    if !config.enabled || !files.0.contains_key(config.content_file()) {
        return Err(invalid(
            "Baseline skills must be enabled and contain their instruction file",
        ));
    }
    Ok(())
}

struct Walk<'a> {
    files: &'a mut RevisionFiles,
    budget: &'a mut CaptureBudget,
    dev_files: Option<&'a DevFileFilter>,
}

fn capture_directory(base: &Path, current: &Path, walk: &mut Walk<'_>) -> Result<()> {
    reject_link(current)?;
    if current
        .strip_prefix(base)
        .map_err(|_error| invalid("Directory escaped root"))?
        .components()
        .count()
        > 32
    {
        return Err(invalid("Authoring tree exceeds maximum directory depth"));
    }
    for entry in fs::read_dir(current).map_err(ManagedError::Io)? {
        let entry = entry.map_err(ManagedError::Io)?;
        let path = entry.path();
        let kind = entry.file_type().map_err(ManagedError::Io)?;
        if kind.is_symlink() {
            return Err(invalid("Authoring trees cannot contain symlinks"));
        }
        if walk
            .dev_files
            .is_some_and(|filter| filter.excludes_on_disk(base, &path, kind.is_dir()))
        {
            continue;
        }
        if kind.is_dir() {
            capture_directory(base, &path, walk)?;
        } else if kind.is_file() {
            capture_file(base, &path, walk.files, walk.budget)?;
        } else {
            return Err(invalid(
                "Authoring trees may contain only regular files and directories",
            ));
        }
    }
    Ok(())
}

fn capture_file(
    base: &Path,
    path: &Path,
    files: &mut RevisionFiles,
    budget: &mut CaptureBudget,
) -> Result<()> {
    let relative = path
        .strip_prefix(base)
        .map_err(|_error| invalid("File escaped authoring root"))?;
    let relative = relative
        .to_str()
        .ok_or_else(|| invalid("Authoring paths must be UTF-8"))?
        .replace('\\', "/");
    systemprompt_models::managed::validate_path(&relative)?;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(ManagedError::Io)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(ManagedError::Io)?;
    budget.bytes = budget
        .bytes
        .checked_add(bytes.len())
        .ok_or_else(|| invalid("Authoring size overflow"))?;
    budget.files += 1;
    if budget.bytes > 8 * 1024 * 1024 || budget.files > 256 {
        return Err(invalid("Captured authoring tree exceeds workspace limits"));
    }
    let file = AssetFile {
        bytes,
        media_type: media_type(path).to_owned(),
        executable: executable(path)?,
    };
    files.0.insert(relative, file);
    Ok(())
}

fn file_manifest(files: &RevisionFiles) -> BTreeMap<String, FileEntry> {
    files
        .0
        .iter()
        .map(|(path, file)| {
            (
                path.clone(),
                FileEntry {
                    digest: AssetDigest::of(&file.bytes),
                    bytes: file.bytes.len() as u64,
                    media_type: file.media_type.clone(),
                    executable: file.executable,
                },
            )
        })
        .collect()
}

fn reject_link(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path)
        .map_err(ManagedError::Io)?
        .file_type()
        .is_symlink()
    {
        return Err(invalid("Authoring roots cannot be symlinks"));
    }
    Ok(())
}

fn media_type(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("md") => "text/markdown",
        Some("yaml" | "yml") => "application/yaml",
        Some("json") => "application/json",
        Some("txt" | "sh" | "py") => "text/plain",
        _ => "application/octet-stream",
    }
}

#[cfg(unix)]
fn executable(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::metadata(path)
        .map_err(ManagedError::Io)?
        .permissions()
        .mode()
        & 0o111
        != 0)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> Result<bool> {
    Ok(matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("sh" | "py")
    ))
}

pub(crate) fn capture_inventory_files(
    services_root: &Path,
    relative: &str,
) -> Result<RevisionFiles> {
    systemprompt_models::managed::validate_path(relative)?;
    let mut path = crate::inventory::catalog::resolve_services_root(services_root)?;
    for component in Path::new(relative).components() {
        path.push(component);
        reject_link(&path)?;
    }
    let capture = || -> Result<RevisionFiles> {
        let mut files = RevisionFiles::default();
        let mut budget = CaptureBudget::default();
        if path.is_dir() {
            let mut walk = Walk {
                files: &mut files,
                budget: &mut budget,
                dev_files: None,
            };
            capture_directory(&path, &path, &mut walk)?;
        } else {
            capture_file(
                path.parent()
                    .ok_or_else(|| invalid("Missing resource parent"))?,
                &path,
                &mut files,
                &mut budget,
            )?;
        }
        files.validate()?;
        Ok(files)
    };
    let first = capture()?;
    if serde_jcs::to_vec(&first)? != serde_jcs::to_vec(&capture()?)? {
        return Err(invalid("Configured resource changed during capture"));
    }
    Ok(first)
}
