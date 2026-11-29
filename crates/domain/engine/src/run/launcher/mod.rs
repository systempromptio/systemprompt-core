//! The launcher's record of a confined session: the authority on its mode,
//! policy, ceiling and grants, kept outside every sandbox.
//!
//! A local `Sandboxed` session is two processes. The launcher runs
//! unconfined and owns this record, in a directory under its data root that
//! no confined process can write: [`Launcher::launch`] refuses a policy
//! whose writable roots, or readable roots when it names them, contain the
//! directory or lie inside it. The runtime is the same program relaunched
//! confined, told its confinement by the launcher's statement
//! ([`ProcessConfinement`]); its own session metadata is a copy for display
//! and for its per-call checks, and nothing here is ever read back from it.
//!
//! A widening is asked in the runtime and answered by the user through the
//! launcher, which records it with [`Launcher::grant`] only after checking
//! it against the instance's current ceiling, and only for a request its own
//! approval path saw approved. The next launch then states the wider policy:
//! [`Launcher::confinement`] needs the instance's current ceiling, and a
//! grant the current ceiling no longer admits is left out.
//!
//! Each record is one JSON file written whole and renamed into place, under
//! an exclusive lock on the record's own lock file.
//!
//! Nothing a confined process wrote is believed at a launch. The record's
//! initial policy is rebuilt from the preset and the settled workspace the
//! launcher itself was given, and a record that differs is refused. Every
//! path is settled here (symlinks resolved) before it is checked against a
//! ceiling or the store, and the sandbox opens each root without following
//! a symlink, so a path swapped after the check fails the launch instead of
//! confining the runtime somewhere else. The runtime's own state (its signed
//! in instance, its session store, its HOME) lives under the launcher's data
//! root ([`Launcher::state`]), outside the workspace and every root the
//! policy grants; that launch alone has it added as a writable root. Tools
//! the runtime starts inherit its file access, so the state holds nothing a
//! tool could use: the confined tree has no keyring (the system-call filter
//! refuses the key calls), so the token is sealed under a key that lives
//! only in the runtime's memory, which the runtime makes non-dumpable before
//! it reads the token and which the filter also keeps tools from reading
//! (`ptrace`, `process_vm_*`, `pidfd_getfd`, `process_madvise`). The state
//! directory is created owner-only (0700) and removed when the run ends
//! ([`Launcher::end`]). A launch holds its workspace's writer slot in the
//! user's writer registry ([`Launcher::take_writer`]) for as long as it runs,
//! and a policy that reaches the registry is refused as one that reaches this
//! store is.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod error;
mod launch;
mod platform;
mod record;
mod settle;
mod writers;

use std::path::{Path, PathBuf};

use crate::environment::{
    ExecutionMode, InstanceSandboxCeiling, SandboxPolicy, SessionSandboxPolicy, WidenPolicyRequest,
    host,
};
use crate::store::SessionId;
use crate::workspace::isolation::{RegistryError, WriterRegistry};
use systemprompt_identifiers::ContextId;

pub use error::LaunchRefused;
pub use record::LaunchRecord;
pub use writers::WriterSlot;

use crate::run::start::{ProcessConfinement, SandboxSettings};

const LAUNCHER: &str = "launcher";
const PROBE: &str = "probe";
const RUNTIME: &str = "runtime";

/// The launcher's store of confined sessions.
#[derive(Debug, Clone)]
pub struct Launcher {
    dir: PathBuf,
    data: PathBuf,
    registry: WriterRegistry,
}

impl Launcher {
    // Why: Opens the store under `data_root`, making it when it does not exist,
    // with the user's writer registry.
    pub fn open(data_root: &Path) -> Result<Self, LaunchRefused> {
        let registry = WriterRegistry::user().map_err(|error| match error {
            RegistryError::Io(error) => LaunchRefused::Store(error),
            other => LaunchRefused::Store(std::io::Error::other(other.to_string())),
        })?;
        Self::open_with(data_root, registry)
    }

    // Why: Opens the store under `data_root` with the writer registry given.
    pub fn open_with(data_root: &Path, registry: WriterRegistry) -> Result<Self, LaunchRefused> {
        let dir = data_root.join(LAUNCHER);
        std::fs::create_dir_all(dir.join(PROBE)).map_err(LaunchRefused::Store)?;
        Ok(Self {
            dir: host::settle(&dir),
            data: host::settle(data_root),
            registry,
        })
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    // Why: Where the runtime of `context` keeps its own state: under the data
    // root, beside the launcher's store and never inside it.
    #[must_use]
    pub fn state(&self, context: &ContextId) -> PathBuf {
        self.data.join(RUNTIME).join(context.as_str())
    }

    // Why: The workspace as every check here sees it: absolute, existing and
    // with every symlink resolved.
    pub fn settle_workspace(workspace: &Path) -> Result<PathBuf, LaunchRefused> {
        settle::workspace(workspace).map(|path| path.as_path().to_path_buf())
    }

    // Why: A widening request with its path settled, which is what the person
    // is shown and what is recorded.
    #[must_use]
    pub fn settle_request(request: &WidenPolicyRequest) -> WidenPolicyRequest {
        settle::request(request)
    }

    // Why: Records a new confined session over `workspace`: a fresh context, the
    // preset policy, the ceiling as it stands now, and no grants.
    pub fn begin(
        &self,
        workspace: &Path,
        settings: &SandboxSettings,
    ) -> Result<LaunchRecord, LaunchRefused> {
        let workspace = settle::workspace(workspace)?;
        let initial = SandboxPolicy::preset(settings.preset, workspace, settings.instance.clone());
        self.separate(&initial)?;
        let launch = LaunchRecord {
            context_id: ContextId::generate(),
            mode: ExecutionMode::Sandboxed,
            initial,
            ceiling: settings.ceiling.clone(),
            granted: Vec::new(),
            session: None,
        };
        record::create(&self.dir, &launch)?;
        Ok(launch)
    }

    // Why: Records a fork of `source`: the same mode, initial policy and ceiling,
    // a new context, and no grants.
    pub fn fork(&self, source: &ContextId) -> Result<LaunchRecord, LaunchRefused> {
        let from = self.record(source)?;
        let fork = LaunchRecord {
            context_id: ContextId::generate(),
            granted: Vec::new(),
            session: None,
            ..from
        };
        record::create(&self.dir, &fork)?;
        Ok(fork)
    }

    pub fn record(&self, context: &ContextId) -> Result<LaunchRecord, LaunchRefused> {
        record::read(&self.dir, context)
    }

    // Why: Notes which session of the runtime's store a context continues. Only
    // which session a relaunch resumes depends on it.
    pub fn set_session(
        &self,
        context: &ContextId,
        session: &SessionId,
    ) -> Result<LaunchRecord, LaunchRefused> {
        record::update(&self.dir, context, |launch| {
            launch.session = Some(session.clone());
            Ok(())
        })
    }

    // Why: Records a widening the launcher's own approval path saw approved. It
    // must be for this context, admitted by the recorded ceiling and the
    // instance's `current` one, and apply over every grant already recorded.
    pub fn grant(
        &self,
        context: &ContextId,
        request: WidenPolicyRequest,
        current: &InstanceSandboxCeiling,
    ) -> Result<LaunchRecord, LaunchRefused> {
        let settled = settle::request(&request);
        if settled != request {
            return Err(LaunchRefused::Moved {
                root: settle::path_of(&request).unwrap_or_default(),
            });
        }
        record::update(&self.dir, context, |launch| {
            current.admits(&request.widening)?;
            if launch
                .granted
                .iter()
                .any(|granted| granted.widening == request.widening)
            {
                return Ok(());
            }
            let mut policy =
                SessionSandboxPolicy::new(launch.context_id.clone(), launch.initial.clone());
            for granted in launch.granted.iter().chain(std::iter::once(&request)) {
                policy.apply(granted, &launch.ceiling)?;
            }
            self.separate(policy.current())?;
            launch.granted.push(request);
            Ok(())
        })
    }

    // Why: What the next launch of `context` over `workspace` is confined by:
    // its record's policy, refused unless it is the one `settings` start from
    // over the settled workspace, with only the grants the instance's current
    // ceiling still admits and whose paths still settle where they did.
    pub fn confinement(
        &self,
        context: &ContextId,
        workspace: &Path,
        settings: &SandboxSettings,
    ) -> Result<ProcessConfinement, LaunchRefused> {
        let launch = self.record(context)?;
        let expected = SandboxPolicy::preset(
            settings.preset,
            settle::workspace(workspace)?,
            settings.instance.clone(),
        );
        if launch.mode != ExecutionMode::Sandboxed || launch.initial != expected {
            return Err(LaunchRefused::RecordChanged {
                context: context.clone(),
            });
        }
        let current = &settings.ceiling;
        let granted = launch
            .granted
            .into_iter()
            .filter(|request| current.admits(&request.widening).is_ok())
            .filter(|request| launch.ceiling.admits(&request.widening).is_ok())
            .filter(|request| &settle::request(request) == request)
            .collect();
        Ok(ProcessConfinement {
            context_id: launch.context_id,
            initial: launch.initial,
            ceiling: current.clone(),
            granted,
        })
    }

    // Why: The policy the next launch of `context` is confined by.
    pub fn policy(
        &self,
        context: &ContextId,
        workspace: &Path,
        settings: &SandboxSettings,
    ) -> Result<SandboxPolicy, LaunchRefused> {
        let confinement = self.confinement(context, workspace, settings)?;
        Ok(confinement.policy()?)
    }
}
