//! The directories the shell hands in, and the names used inside a project.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

/// The directories the engine may use, filled by the shell. Nothing in this
/// crate derives them itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub home: PathBuf,
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    pub state: PathBuf,
    pub tmp: PathBuf,
}

/// Names and limits used when looking for configuration: the project directory,
/// the settings file name, whether `.claude` and `.agents` directories are
/// honoured, and the per-file cap on instruction text.
///
/// The project directory and settings file name belong to the composing host,
/// so [`Layout::new`] takes them; core holds no default for either.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub project_dir: String,
    pub settings_file: String,
    pub compat_dirs: bool,
    pub instruction_limit: usize,
}

impl Layout {
    pub fn new(project_dir: impl Into<String>, settings_file: impl Into<String>) -> Self {
        Self {
            project_dir: project_dir.into(),
            settings_file: settings_file.into(),
            compat_dirs: true,
            instruction_limit: 64 * 1024,
        }
    }

    pub fn global_settings(&self, paths: &Paths) -> PathBuf {
        paths.config.join(&self.settings_file)
    }

    pub fn project_settings(&self, dir: &Path) -> [PathBuf; 2] {
        [
            dir.join(&self.settings_file),
            dir.join(&self.project_dir).join(&self.settings_file),
        ]
    }

    pub fn project_root(&self, dir: &Path) -> PathBuf {
        dir.join(&self.project_dir)
    }
}

pub(crate) fn home_relative(value: &str) -> Option<&str> {
    if value == "~" {
        return Some("");
    }
    value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
}

pub(crate) fn expand_home(value: &str, home: &Path) -> PathBuf {
    match home_relative(value) {
        Some("") => home.to_path_buf(),
        Some(rest) => home.join(rest),
        None => PathBuf::from(value),
    }
}

pub(crate) fn display_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
