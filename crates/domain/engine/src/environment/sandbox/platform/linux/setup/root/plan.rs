//! The steps that build a confined process's own root, planned in the
//! launcher before the fork: which directories and files to make in the new
//! root, which symlinks to recreate and which paths of the node to bind.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;
use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use super::super::super::DEVICES;
use super::super::cstring;

const PROC: &str = "/proc";
const DEV: &str = "/dev";
const DEVICE_LINKS: [&str; 4] = ["/dev/fd", "/dev/stdin", "/dev/stdout", "/dev/stderr"];
const HOSTS: &str = "/etc/hosts";

pub(super) enum Step {
    Dir(CString),
    File(CString),
    Link {
        target: CString,
        at: CString,
    },
    Bind {
        source: CString,
        at: CString,
        flags: libc::c_ulong,
    },
}

pub(super) fn path_c(path: &Path) -> io::Result<CString> {
    cstring(path.as_os_str().as_bytes())
}

pub(super) struct Planner {
    pub(super) staging: PathBuf,
    pub(super) steps: Vec<Step>,
    made: HashSet<PathBuf>,
    covered: Vec<PathBuf>,
}

impl Planner {
    pub(super) fn new(staging: PathBuf) -> Self {
        Self {
            staging,
            steps: Vec::new(),
            made: HashSet::new(),
            covered: Vec::new(),
        }
    }

    // Why: every source in order of depth, then the devices, `/proc` (bound
    // from the node only when the process has no pid namespace mounting its
    // own) and the name file over `/etc/hosts`.
    pub(super) fn lay_out(
        &mut self,
        sources: &[&Path],
        hosts: Option<&Path>,
        own_proc: bool,
    ) -> io::Result<()> {
        for source in sources {
            self.source(source)?;
        }
        self.devices()?;
        self.dir(Path::new(PROC))?;
        if !own_proc {
            let at = self.inside(Path::new(PROC));
            self.bind(Path::new(PROC), &at, libc::MS_BIND | libc::MS_REC)?;
        }
        if let Some(hosts) = hosts {
            let at = self.inside(Path::new(HOSTS));
            self.bind(hosts, &at, libc::MS_BIND)?;
        }
        Ok(())
    }

    pub(super) fn inside(&self, path: &Path) -> PathBuf {
        self.staging
            .join(path.strip_prefix("/").unwrap_or(path))
    }

    fn dir(&mut self, path: &Path) -> io::Result<()> {
        let at = self.inside(path);
        if self.made.insert(at.clone()) {
            self.steps.push(Step::Dir(path_c(&at)?));
        }
        Ok(())
    }

    fn parents(&mut self, path: &Path) -> io::Result<()> {
        let mut ancestors: Vec<&Path> = path
            .ancestors()
            .skip(1)
            .filter(|ancestor| ancestor.parent().is_some())
            .collect();
        ancestors.reverse();
        for ancestor in ancestors {
            self.dir(ancestor)?;
        }
        Ok(())
    }

    fn reached(&self, path: &Path) -> bool {
        self.covered.iter().any(|covered| path.starts_with(covered))
    }

    fn source(&mut self, path: &Path) -> io::Result<()> {
        if self.reached(path) || path.starts_with(PROC) || path.starts_with(DEV) {
            return Ok(());
        }
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        self.parents(path)?;
        let at = self.inside(path);
        if meta.file_type().is_symlink() {
            self.steps.push(Step::Link {
                target: path_c(&std::fs::read_link(path)?)?,
                at: path_c(&at)?,
            });
        } else if meta.is_dir() {
            self.dir(path)?;
            self.bind(path, &at, libc::MS_BIND | libc::MS_REC)?;
        } else {
            self.steps.push(Step::File(path_c(&at)?));
            self.bind(path, &at, libc::MS_BIND)?;
        }
        self.covered.push(path.to_path_buf());
        Ok(())
    }

    fn bind(&mut self, source: &Path, at: &Path, flags: libc::c_ulong) -> io::Result<()> {
        self.steps.push(Step::Bind {
            source: path_c(source)?,
            at: path_c(at)?,
            flags,
        });
        Ok(())
    }

    fn devices(&mut self) -> io::Result<()> {
        self.dir(Path::new(DEV))?;
        for device in DEVICES.iter().map(Path::new).filter(|path| path.exists()) {
            let at = self.inside(device);
            self.steps.push(Step::File(path_c(&at)?));
            self.bind(device, &at, libc::MS_BIND)?;
        }
        for link in DEVICE_LINKS.iter().map(Path::new) {
            if let Ok(target) = std::fs::read_link(link) {
                self.steps.push(Step::Link {
                    target: path_c(&target)?,
                    at: path_c(&self.inside(link))?,
                });
            }
        }
        Ok(())
    }
}
