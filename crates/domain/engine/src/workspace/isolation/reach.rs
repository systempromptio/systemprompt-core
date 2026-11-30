//! What one host-side git call over a repository may reach: the repository's
//! working tree to read, and, for a call that changes it, the repository's
//! own `.git` directory and the one working copy the call is about to
//! write. Every path is settled here, from the directory the engine was
//! given, before git runs.
//!
//! A call that writes needs the repository's git directory named exactly:
//! the repository's own `.git` when it is a directory (not a symlink), or,
//! for a linked working copy, the common git directory its gitdir file names
//! only when that repository itself records this working copy (its
//! `worktrees/<name>/gitdir` points back here). Anything else is refused, so
//! a gitdir file or `commondir` planted in a working tree never chooses which
//! directory host-side git may write.
//!
//! A `.git` that is a symlink is refused for reading as for writing.
//!
//! A call that reads may read what a gitdir file names only when that is
//! such a recorded working copy, or a git directory inside the `.git` of a
//! repository holding this one (a submodule's); a gitdir file naming anything
//! else is refused, so it never makes another of the user's paths readable.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use super::error::{IsolationError, NotARepository};
use crate::environment::sandbox::ToolConfinement;

const DOT_GIT: &str = ".git";
const GITDIR: &str = "gitdir:";
const COMMONDIR: &str = "commondir";
const CONFIG: &str = "config";
const WORKTREES: &str = "worktrees";

#[derive(Debug, Clone)]
pub(super) struct Reach {
    pub(super) repository: PathBuf,
    pub(super) config: Option<PathBuf>,
    readable: Vec<PathBuf>,
    writable: Vec<PathBuf>,
    removable: Vec<PathBuf>,
}

impl Reach {
    // Why: Reading the repository that holds `dir`: its working tree, and the
    // directories a gitdir file there names, read only.
    pub(super) fn reading(dir: &Path) -> Result<Self, IsolationError> {
        let refuse = |reason| IsolationError::NotARepository {
            path: dir.to_path_buf(),
            reason,
        };
        let settled =
            std::fs::canonicalize(dir).map_err(|_missing| refuse(NotARepository::Missing))?;
        let Some(top) = settled
            .ancestors()
            .find(|candidate| candidate.join(DOT_GIT).symlink_metadata().is_ok())
        else {
            return Err(refuse(NotARepository::NoRepository {
                detail: "no .git entry in it or above it".to_owned(),
            }));
        };
        let dot = top.join(DOT_GIT);
        if dot
            .symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink())
        {
            return Err(IsolationError::Unconfinable {
                path: top.to_path_buf(),
                reason: "its .git is a symlink, so the git directory git would read cannot be named",
            });
        }
        let mut readable = vec![top.to_path_buf()];
        let config = if dot.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            Some(dot.join(CONFIG))
        } else {
            let named = linked(&dot);
            let inside = |git: &PathBuf| {
                top.ancestors().any(|above| {
                    let holder = above.join(DOT_GIT);
                    holder.symlink_metadata().is_ok_and(|meta| meta.is_dir())
                        && git.starts_with(&holder)
                })
            };
            if recorded_common(top).is_none() && !named.iter().all(inside) {
                return Err(IsolationError::Unconfinable {
                    path: top.to_path_buf(),
                    reason: "its gitdir file names a git directory that is neither a working copy \
                             its repository records nor inside a repository holding it",
                });
            }
            let config = named.last().map(|git| git.join(CONFIG));
            readable.extend(named);
            config
        };
        Ok(Self {
            repository: top.to_path_buf(),
            config,
            readable,
            writable: Vec::new(),
            removable: Vec::new(),
        })
    }

    // Why: Writing the repository's own `.git` directory and the working copy
    // at `copy`, which must exist; its parent may have it removed.
    pub(super) fn writing(repository: &Path, copy: &Path) -> Result<Self, IsolationError> {
        let top = std::fs::canonicalize(repository).map_err(|_missing| {
            IsolationError::NotARepository {
                path: repository.to_path_buf(),
                reason: NotARepository::Missing,
            }
        })?;
        let dot = top.join(DOT_GIT);
        let git = if dot.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            dot
        } else {
            recorded_common(&top).ok_or_else(|| IsolationError::Unconfinable {
                path: top.clone(),
                reason: "its .git is neither a directory of its own nor a working copy its \
                         repository records, so the git directory to write cannot be named",
            })?
        };
        let copy =
            std::fs::canonicalize(copy).map_err(|_missing| IsolationError::NotARepository {
                path: copy.to_path_buf(),
                reason: NotARepository::Missing,
            })?;
        let removable = copy.parent().map(Path::to_path_buf).into_iter().collect();
        Ok(Self {
            repository: top.clone(),
            config: Some(git.join(CONFIG)),
            readable: vec![top],
            writable: vec![git, copy],
            removable,
        })
    }

    // Why: The common git directory whose configuration git reads, which for a
    // linked working copy lies outside its working tree.
    pub(super) fn common(&self) -> Option<&Path> {
        self.config.as_deref().and_then(Path::parent)
    }

    pub(super) fn confinement(&self, executable: Vec<PathBuf>) -> ToolConfinement {
        ToolConfinement {
            executable,
            readable: self.readable.clone(),
            writable: self.writable.clone(),
            removable: self.removable.clone(),
        }
    }
}

// Why: The settled directories a gitdir file and its `commondir` name.
fn linked(dot: &Path) -> Vec<PathBuf> {
    let Some(base) = dot.parent() else {
        return Vec::new();
    };
    let Some(named) = std::fs::read_to_string(dot).ok().and_then(|text| {
        text.trim()
            .strip_prefix(GITDIR)
            .map(|named| base.join(named.trim()))
    }) else {
        return Vec::new();
    };
    let Ok(named) = std::fs::canonicalize(named) else {
        return Vec::new();
    };
    let common = std::fs::read_to_string(named.join(COMMONDIR))
        .ok()
        .and_then(|common| std::fs::canonicalize(named.join(common.trim())).ok());
    std::iter::once(named).chain(common).collect()
}

// Why: The common git directory of the linked working copy at `top`, only
// when it is a `.git` directory whose `worktrees/<name>` is the directory
// `top`'s gitdir file names and records `top` back.
fn recorded_common(top: &Path) -> Option<PathBuf> {
    let dot = top.join(DOT_GIT);
    let named = linked(&dot);
    let [gitdir, common] = named.as_slice() else {
        return None;
    };
    let real = common.file_name().is_some_and(|name| name == DOT_GIT)
        && common.symlink_metadata().is_ok_and(|meta| meta.is_dir());
    if !real || gitdir.parent() != Some(common.join(WORKTREES).as_path()) {
        return None;
    }
    let back = std::fs::read_to_string(gitdir.join("gitdir")).ok()?;
    let back = std::fs::canonicalize(back.trim()).ok()?;
    (back == dot).then(|| common.clone())
}
