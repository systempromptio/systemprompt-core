//! The servers of one worktree and the choice of servers for a file.
//!
//! The candidates are fixed at construction from the configuration alone. A
//! server's program is looked up on the search path the first time a call
//! needs that server, and the answer is kept for the life of the set. A
//! built-in is offered only when its program is found and no earlier member
//! of its group is.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::builtins::BUILTINS;
use super::{LspConfig, ServerId, ServerSpec};
use crate::lsp::paths::{self, ProgramSearch};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("command `{command}` was not found")]
pub(crate) struct MissingCommand {
    command: String,
}

#[derive(Debug, Clone, Copy)]
enum Origin {
    Configured,
    Builtin { group: Option<&'static str> },
}

#[derive(Debug)]
pub(crate) struct Resolved {
    pub(crate) spec: Arc<ServerSpec>,
    origin: Origin,
    program: OnceLock<Option<PathBuf>>,
}

impl Resolved {
    fn new(spec: ServerSpec, origin: Origin) -> Self {
        Self {
            spec: Arc::new(spec),
            origin,
            program: OnceLock::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Servers {
    candidates: Vec<Resolved>,
    search_path: Option<OsString>,
    path_ext: Option<OsString>,
    base: PathBuf,
}

impl Servers {
    pub(crate) fn new(config: &LspConfig, base: &Path) -> Self {
        let disabled: HashSet<&ServerId> = config.disabled.iter().collect();
        let configured: HashSet<&ServerId> = config.servers.iter().map(|spec| &spec.id).collect();
        let taken_groups: HashSet<&'static str> = BUILTINS
            .iter()
            .filter(|builtin| configured.contains(&ServerId::new(builtin.id)))
            .filter_map(|builtin| builtin.group)
            .collect();

        let mut candidates = Vec::new();
        let mut seen: HashSet<&ServerId> = HashSet::new();
        for spec in &config.servers {
            if disabled.contains(&spec.id) || !seen.insert(&spec.id) {
                continue;
            }
            candidates.push(Resolved::new(spec.clone(), Origin::Configured));
        }
        if config.builtins {
            for builtin in BUILTINS {
                let id = ServerId::new(builtin.id);
                if configured.contains(&id) || disabled.contains(&id) {
                    continue;
                }
                if builtin
                    .group
                    .is_some_and(|group| taken_groups.contains(group))
                {
                    continue;
                }
                candidates.push(Resolved::new(
                    builtin.spec(),
                    Origin::Builtin {
                        group: builtin.group,
                    },
                ));
            }
        }
        Self {
            candidates,
            search_path: config.search_path.clone(),
            path_ext: config.path_ext.clone(),
            base: base.to_path_buf(),
        }
    }

    /// The ids of every candidate, without looking any program up.
    pub(crate) fn candidate_names(&self) -> Vec<&str> {
        self.candidates
            .iter()
            .map(|server| server.spec.id.as_str())
            .collect()
    }

    /// The servers on offer. This looks up the program of every built-in.
    pub(crate) fn offered(&self) -> impl Iterator<Item = &Resolved> {
        self.candidates
            .iter()
            .enumerate()
            .filter(|(index, _)| self.is_offered(*index))
            .map(|(_, server)| server)
    }

    pub(crate) fn program(&self, server: &Resolved) -> Result<PathBuf, MissingCommand> {
        self.locate(server).cloned().ok_or_else(|| MissingCommand {
            command: server.spec.command.clone(),
        })
    }

    pub(crate) fn select<'a>(
        &'a self,
        file: &Path,
        worktree: &Path,
    ) -> Vec<(&'a Resolved, PathBuf)> {
        self.candidates
            .iter()
            .enumerate()
            .filter(|(_, server)| server.spec.handles(file))
            .filter(|(index, _)| self.is_offered(*index))
            .filter_map(|(_, server)| {
                root_for(&server.spec, file, worktree).map(|root| (server, root))
            })
            .collect()
    }

    fn locate<'a>(&self, server: &'a Resolved) -> Option<&'a PathBuf> {
        server
            .program
            .get_or_init(|| {
                let search = ProgramSearch {
                    path: self.search_path.as_deref(),
                    path_ext: self.path_ext.as_deref(),
                    base: &self.base,
                };
                paths::find_program(&server.spec.command, &search)
            })
            .as_ref()
    }

    fn is_offered(&self, index: usize) -> bool {
        let Some(server) = self.candidates.get(index) else {
            return false;
        };
        let Origin::Builtin { group } = server.origin else {
            return true;
        };
        if self.locate(server).is_none() {
            return false;
        }
        let Some(group) = group else {
            return true;
        };
        !self.candidates[..index].iter().any(|earlier| {
            matches!(earlier.origin, Origin::Builtin { group: Some(other) } if other == group)
                && self.locate(earlier).is_some()
        })
    }
}

fn root_for(spec: &ServerSpec, file: &Path, worktree: &Path) -> Option<PathBuf> {
    if !file.starts_with(worktree) || file == worktree {
        return None;
    }
    let start = file.parent()?;
    for marker in &spec.root_markers {
        let mut dir = start;
        loop {
            if marker_present(dir, marker) {
                return Some(dir.to_path_buf());
            }
            if dir == worktree {
                break;
            }
            match dir.parent() {
                Some(parent) => dir = parent,
                None => break,
            }
        }
    }
    Some(worktree.to_path_buf())
}

fn marker_present(dir: &Path, marker: &str) -> bool {
    marker.strip_prefix('*').map_or_else(
        || dir.join(marker).exists(),
        |suffix| {
            std::fs::read_dir(dir).is_ok_and(|entries| {
                entries
                    .flatten()
                    .any(|entry| entry.file_name().to_string_lossy().ends_with(suffix))
            })
        },
    )
}
