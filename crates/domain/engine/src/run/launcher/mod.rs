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
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod record;

use std::path::{Path, PathBuf};

use crate::environment::sandbox::{self, ConfinedProcess};
use crate::environment::{
    AbsolutePath, EnvironmentError, Exceeds, ExecutionMode, InstanceSandboxCeiling, ProcessSpec,
    ReadScope, SandboxPolicy, SessionSandboxPolicy, WidenPolicyRequest, WideningRefused, host,
};
use crate::store::SessionId;
use systemprompt_identifiers::ContextId;

pub use record::LaunchRecord;

use crate::run::start::{ConfinementRefused, ProcessConfinement, SandboxSettings};

const LAUNCHER: &str = "launcher";
const PROBE: &str = "probe";

/// Why the launcher refused.
#[derive(Debug, thiserror::Error)]
pub enum LaunchRefused {
    #[error("the launcher's record could not be read or written")]
    Store(#[source] std::io::Error),
    #[error("the launcher has no record of context {context}")]
    Unknown { context: ContextId },
    #[error("the launcher's record of context {context} does not decode")]
    Unreadable {
        context: ContextId,
        #[source]
        source: serde_json::Error,
    },
    #[error("the launcher's record of context {context} names another context")]
    OtherContext { context: ContextId },
    #[error("the launcher already has a record of context {context}")]
    Exists { context: ContextId },
    #[error(
        "the policy reaches {}, where the launcher keeps its record",
        root.display()
    )]
    StoreReachable { root: PathBuf },
    #[error("the widening exceeds the instance's current ceiling")]
    Exceeds(#[from] Exceeds),
    #[error("the widening does not apply to this session's policy")]
    Widening(#[from] WideningRefused),
    #[error("the recorded widenings do not apply")]
    Confinement(#[from] ConfinementRefused),
    #[error("the workspace is not an absolute path")]
    RelativeWorkspace,
    #[error("the confined runtime could not be launched")]
    Launch(#[source] EnvironmentError),
}

/// The launcher's store of confined sessions.
#[derive(Debug, Clone)]
pub struct Launcher {
    dir: PathBuf,
}

impl Launcher {
    // Why: Opens the store under `data_root`, making it when it does not exist.
    pub fn open(data_root: &Path) -> Result<Self, LaunchRefused> {
        let dir = data_root.join(LAUNCHER);
        std::fs::create_dir_all(dir.join(PROBE)).map_err(LaunchRefused::Store)?;
        Ok(Self {
            dir: host::settle(&dir),
        })
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    // Why: Records a new confined session over `workspace`: a fresh context, the
    // preset policy, the ceiling as it stands now, and no grants.
    pub fn begin(
        &self,
        workspace: &Path,
        settings: &SandboxSettings,
    ) -> Result<LaunchRecord, LaunchRefused> {
        let workspace = AbsolutePath::try_new(workspace.to_path_buf())
            .map_err(|_relative| LaunchRefused::RelativeWorkspace)?;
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

    // Why: What the next launch of `context` is confined by: its record's
    // policy, with only the grants the instance's `current` ceiling still
    // admits.
    pub fn confinement(
        &self,
        context: &ContextId,
        current: &InstanceSandboxCeiling,
    ) -> Result<ProcessConfinement, LaunchRefused> {
        let launch = self.record(context)?;
        let granted = launch
            .granted
            .into_iter()
            .filter(|request| current.admits(&request.widening).is_ok())
            .filter(|request| launch.ceiling.admits(&request.widening).is_ok())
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
        current: &InstanceSandboxCeiling,
    ) -> Result<SandboxPolicy, LaunchRefused> {
        let confinement = self.confinement(context, current)?;
        Ok(confinement.policy()?)
    }

    // Why: Starts `spec` confined by `confinement`, with the probe it verifies
    // itself against. Refused when the policy could reach this store.
    pub fn launch(
        &self,
        confinement: &ProcessConfinement,
        spec: &ProcessSpec,
    ) -> Result<ConfinedProcess, LaunchRefused> {
        let policy = confinement.policy()?;
        self.separate(&policy)?;
        let probe = sandbox::probe_variable(&self.dir.join(PROBE)).map_err(LaunchRefused::Store)?;
        let mut spec = spec.clone();
        spec.env.push(probe);
        sandbox::launch(&policy, &spec).map_err(LaunchRefused::Launch)
    }

    // Why: Refuses a policy whose writable roots, or readable roots when it names
    // them, contain this store or lie inside it.
    pub fn separate(&self, policy: &SandboxPolicy) -> Result<(), LaunchRefused> {
        let named = match &policy.readable_roots {
            ReadScope::Everything => &[][..],
            ReadScope::Roots(roots) => roots.as_slice(),
        };
        for root in policy.writable_roots.iter().chain(named) {
            let settled = host::settle(root.as_path());
            if settled.starts_with(&self.dir) || self.dir.starts_with(&settled) {
                return Err(LaunchRefused::StoreReachable { root: settled });
            }
        }
        Ok(())
    }
}
