//! [`HeadlessRoleLauncher`]: the production [`RoleLauncher`]. It starts this
//! binary's own `headless remote` role inside the Linux sandbox.
//!
//! Only the `Sandbox` level exists on this launcher; `Container` and
//! `MicroVm` are reported unavailable and refused, never run as `Sandbox`.
//! A node with no sandbox backend reports `Sandbox` unavailable too, and
//! the start is refused.
//!
//! The policy is the instance's: the session's own root is the only
//! writable one, reads are limited to the system's program and library
//! directories, the binary's own directory and the session root (so no
//! other session's workspace is readable), and the instance is the only
//! network destination. The role is issued a personal access token for the
//! session's owner alone, written as the first line of its standard input
//! and held only in the role's memory; the token is revoked when the role is
//! finished.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_engine::environment::sandbox::{self, ConfinedProcess};
use systemprompt_engine::environment::{
    EnvironmentPolicy, NetworkPolicy, ProcessSpec, ReadScope, SandboxPolicy,
};
use systemprompt_models::sessions::{
    AbsolutePath, ModeAvailability, ModeUnavailable, NetworkDestination, RemoteIsolation,
};
use tokio::io::{AsyncWriteExt, BufReader};

use systemprompt_agent_runs::RemoteStartError;
use systemprompt_agent_runs::credentials::{
    IssueRunCredentials, RunCredentialLimits, RunCredentialService, RunCredentials,
};
use systemprompt_agent_runs::remote::{
    RoleGuard, RoleLaunch, RoleLauncher, RoleLimits, RoleProcess,
};
use systemprompt_engine::environment::ProcessLimits;

const SYSTEM_READ_ROOTS: [&str; 8] = [
    "/usr", "/lib", "/lib64", "/bin", "/sbin", "/etc", "/dev", "/proc",
];
const PASS_THROUGH: [&str; 3] = ["PATH", "LANG", "LC_ALL"];
const CREDENTIAL_GRACE: Duration = Duration::from_secs(300);
const FINISH_GRACE: Duration = Duration::from_secs(10);

/// The program and arguments that start this node's headless binary, the
/// instance it signs in to, and the credential issuer for its token.
#[derive(Clone)]
pub struct HeadlessRoleLauncher {
    program: PathBuf,
    role_args: Vec<OsString>,
    instance_url: String,
    instance: NetworkDestination,
    credentials: RunCredentialService,
}

impl std::fmt::Debug for HeadlessRoleLauncher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeadlessRoleLauncher")
            .field("program", &self.program)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

fn destination_of(url: &str) -> Option<NetworkDestination> {
    let parsed = url::Url::parse(url).ok()?;
    Some(NetworkDestination {
        host: parsed.host_str()?.to_owned(),
        port: parsed.port_or_known_default()?,
    })
}

const fn limits_of(limits: RoleLimits) -> ProcessLimits {
    ProcessLimits {
        processes: limits.processes,
        memory_bytes: limits.memory_bytes,
        cpu_seconds: limits.cpu_seconds,
    }
}

fn absolute(path: &Path) -> Result<AbsolutePath, RemoteStartError> {
    AbsolutePath::try_new(path).map_err(|relative| {
        RemoteStartError::Launch(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not absolute", relative.0.display()),
        )))
    })
}

impl HeadlessRoleLauncher {
    pub fn new(
        program: PathBuf,
        role_args: Vec<OsString>,
        instance_url: &str,
        credentials: RunCredentialService,
    ) -> Option<Self> {
        Some(Self {
            program,
            role_args,
            instance: destination_of(instance_url)?,
            instance_url: instance_url.trim_end_matches('/').to_owned(),
            credentials,
        })
    }

    fn policy(&self, launch: &RoleLaunch<'_>) -> Result<SandboxPolicy, RemoteStartError> {
        let root = absolute(launch.root)?;
        let mut readable: Vec<AbsolutePath> = SYSTEM_READ_ROOTS
            .iter()
            .map(Path::new)
            .filter(|path| path.exists())
            .map(absolute)
            .collect::<Result<_, _>>()?;
        if let Some(dir) = self.program.parent() {
            readable.push(absolute(dir)?);
        }
        readable.push(root.clone());
        Ok(SandboxPolicy {
            writable_roots: vec![root],
            readable_roots: ReadScope::Roots(readable),
            network: NetworkPolicy::Allowlist(vec![self.instance.clone()]),
            process: limits_of(launch.process),
            environment: EnvironmentPolicy {
                pass_through: PASS_THROUGH.iter().map(|name| (*name).to_owned()).collect(),
            },
        })
    }

    fn spec(&self, launch: &RoleLaunch<'_>, role: &[OsString]) -> ProcessSpec {
        let mut args = self.role_args.clone();
        args.extend(role.iter().cloned());
        ProcessSpec {
            program: self.program.clone().into_os_string(),
            args,
            cwd: launch.workspace.to_path_buf(),
            env: Vec::new(),
        }
    }

    async fn confined(
        &self,
        launch: RoleLaunch<'_>,
        credentials: &RunCredentials,
    ) -> Result<(ConfinedProcess, RoleStreams), RemoteStartError> {
        let policy = self.policy(&launch)?;
        let mut role: Vec<OsString> = vec![
            "remote".into(),
            "--instance".into(),
            self.instance_url.clone().into(),
            "--workspace".into(),
            launch.workspace.as_os_str().to_owned(),
            "--data-root".into(),
            launch.data_root.as_os_str().to_owned(),
            "--agent".into(),
            launch.agent.as_str().into(),
            "--timeout".into(),
            launch.wall_clock.as_secs().max(1).to_string().into(),
        ];
        role.extend(["--prompt".into(), launch.prompt.into()]);
        let mut process = sandbox::launch(&policy, &self.spec(&launch, &role))
            .map_err(|error| RemoteStartError::Launch(Box::new(error)))?;
        let stdout = process.child().stdout.take();
        let stdin = process.child().stdin.take();
        let (Some(stdout), Some(mut stdin)) = (stdout, stdin) else {
            return Err(RemoteStartError::Launch(Box::new(std::io::Error::other(
                "the remote role has no standard streams",
            ))));
        };
        stdin
            .write_all(format!("{}\n", credentials.pat.as_str()).as_bytes())
            .await?;
        Ok((process, RoleStreams { stdout, stdin }))
    }
}

struct RoleStreams {
    stdout: tokio::process::ChildStdout,
    stdin: tokio::process::ChildStdin,
}

struct HeadlessGuard {
    process: Option<ConfinedProcess>,
    credentials: RunCredentials,
    issuer: RunCredentialService,
}

#[async_trait]
impl RoleGuard for HeadlessGuard {
    async fn finish(mut self: Box<Self>) {
        if let Some(mut process) = self.process.take() {
            match tokio::time::timeout(FINISH_GRACE, process.wait()).await {
                Ok(Ok(status)) => tracing::debug!(%status, "remote role exited"),
                Ok(Err(error)) => tracing::warn!(%error, "remote role exit not read"),
                Err(_elapsed) => tracing::warn!("remote role outlived its grace; killed"),
            }
        }
        if let Err(error) = self.issuer.revoke(&self.credentials).await {
            tracing::warn!(%error, "remote role credentials not revoked");
        }
    }
}

#[async_trait]
impl RoleLauncher for HeadlessRoleLauncher {
    fn isolation(&self, level: RemoteIsolation) -> ModeAvailability {
        match level {
            RemoteIsolation::Sandbox => sandbox::availability(),
            RemoteIsolation::Container | RemoteIsolation::MicroVm => {
                ModeAvailability::Unavailable {
                    reason: ModeUnavailable::NoSandboxBackend,
                }
            },
        }
    }

    async fn start(&self, launch: RoleLaunch<'_>) -> Result<RoleProcess, RemoteStartError> {
        if let ModeAvailability::Unavailable { reason } = self.isolation(launch.isolation) {
            return Err(RemoteStartError::IsolationUnavailable {
                isolation: launch.isolation,
                reason,
            });
        }
        let credentials = self
            .credentials
            .issue(IssueRunCredentials {
                user_id: launch.owner.clone(),
                name: format!("remote-session-{}", launch.context_id),
                ttl: launch.wall_clock + CREDENTIAL_GRACE,
                scopes: Vec::new(),
                plugin_id: None,
                limits: RunCredentialLimits::default(),
                purpose: None,
            })
            .await
            .map_err(|error| RemoteStartError::Launch(Box::new(error)))?;
        match self.confined(launch, &credentials).await {
            Ok((process, streams)) => Ok(RoleProcess {
                output: Box::new(BufReader::new(streams.stdout)),
                input: Box::new(streams.stdin),
                guard: Box::new(HeadlessGuard {
                    process: Some(process),
                    credentials,
                    issuer: self.credentials.clone(),
                }),
            }),
            Err(error) => {
                if let Err(revoke) = self.credentials.revoke(&credentials).await {
                    tracing::warn!(error = %revoke, "remote role credentials not revoked");
                }
                Err(error)
            },
        }
    }
}
