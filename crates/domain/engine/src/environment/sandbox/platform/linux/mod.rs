//! The Linux backend. Files: Landlock, built from the policy's roots and
//! enforced from just before the program runs. Network: a namespace of the
//! process's own, whose only interface is loopback; each allowlisted
//! destination is a listening socket on loopback that the child creates
//! inside its namespace and hands to the launcher, which accepts on it and
//! connects to the real destination from outside. Host names resolve to
//! those loopback addresses through a name file bound over `/etc/hosts` in
//! a mount namespace of the process's own. Unix-domain sockets: refused by
//! a system-call filter, since Landlock does not mediate `connect` on a
//! pathname socket. Signals and abstract sockets: scoped to the Landlock
//! domain from ABI 6. Limits: resource limits, and a delegated cgroup leaf
//! when one is given. Only the program file itself is readable, never the
//! directory it sits in. Nothing here needs a privilege or a helper program.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod cgroup;
mod landlock;
mod relay;
mod seccomp;
mod setup;

use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};

use systemprompt_models::sessions::{AbsolutePath, ModeUnavailable, PathAccess, PolicyWidening};

pub use self::cgroup::CgroupLeaf;
use self::landlock::Ruleset;
use self::setup::{Confinement, MAX_ROUTES, Setup};
use super::ConfinedProcess;
use crate::environment::contract::ProcessSpec;
use crate::environment::error::{EnvironmentError, SandboxDenial};
use crate::environment::host;
use crate::environment::policy::{NetworkPolicy, ReadScope, SandboxPolicy};
use crate::environment::sandbox::Guarantee;

const MARKER: &str = "SYSTEMPROMPT_SANDBOXED";

const SYSTEM_READ: [&str; 9] = [
    "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/proc", "/dev",
];

const DEVICES: [&str; 5] = [
    "/dev/null",
    "/dev/zero",
    "/dev/full",
    "/dev/tty",
    "/dev/urandom",
];

const RESTRICTED_USERNS: [(&str, &str); 2] = [
    (
        "/proc/sys/kernel/apparmor_restrict_unprivileged_userns",
        "1",
    ),
    ("/proc/sys/kernel/unprivileged_userns_clone", "0"),
];

fn read_trimmed(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

pub(in crate::environment::sandbox) fn probe() -> Result<(), ModeUnavailable> {
    if landlock::abi().is_none() || !seccomp::supported() {
        return Err(ModeUnavailable::NoSandboxBackend);
    }
    let namespaces = read_trimmed("/proc/sys/user/max_user_namespaces")
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(0);
    if namespaces == 0 {
        return Err(ModeUnavailable::NoSandboxBackend);
    }
    for (switch, refusing) in RESTRICTED_USERNS {
        if read_trimmed(switch).as_deref() == Some(refusing) {
            return Err(ModeUnavailable::NoSandboxBackend);
        }
    }
    Ok(())
}

pub(in crate::environment::sandbox) fn guarantees(cgroup_parent: Option<&Path>) -> Vec<Guarantee> {
    let Some(abi) = landlock::abi().filter(|_| probe().is_ok()) else {
        return Vec::new();
    };
    let mut enforced = vec![
        Guarantee::FileScope,
        Guarantee::NetworkNamespace,
        Guarantee::UnixSocketRefusal,
    ];
    if landlock::scopes_signals(abi) {
        enforced.push(Guarantee::SignalScope);
    }
    if cgroup_parent.is_some_and(cgroup::delegated) {
        enforced.push(Guarantee::ProcessTree);
    }
    enforced
}

pub(in crate::environment::sandbox) fn cgroup_leaf(
    parent: &Path,
    name: &str,
    limits: crate::environment::policy::ProcessLimits,
) -> Result<CgroupLeaf, EnvironmentError> {
    CgroupLeaf::create(parent, name, limits).map_err(EnvironmentError::Io)
}

pub(in crate::environment::sandbox) fn is_confined() -> bool {
    let marked = std::env::var_os(MARKER).is_some_and(|value| value == "1");
    let no_new_privs = read_trimmed("/proc/self/status").is_some_and(|status| {
        status
            .lines()
            .any(|line| line.split_whitespace().eq(["NoNewPrivs:", "1"]))
    });
    marked && no_new_privs
}

#[derive(Debug, Clone)]
struct Route {
    inside: SocketAddrV4,
    host: String,
    port: u16,
}

fn invalid(message: String) -> EnvironmentError {
    EnvironmentError::Io(io::Error::new(io::ErrorKind::InvalidInput, message))
}

fn plan_routes(policy: &SandboxPolicy) -> Result<(Vec<Route>, Option<String>), EnvironmentError> {
    let NetworkPolicy::Allowlist(destinations) = &policy.network else {
        return Ok((Vec::new(), None));
    };
    if destinations.len() > MAX_ROUTES {
        return Err(invalid(format!(
            "a sandbox bridges at most {MAX_ROUTES} destinations, the policy names {}",
            destinations.len()
        )));
    }
    let mut named: BTreeMap<&str, Ipv4Addr> = BTreeMap::new();
    let mut routes = Vec::with_capacity(destinations.len());
    for destination in destinations {
        let host = destination.host.as_str();
        let ip = match host.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) if ip.is_loopback() => ip,
            Ok(_) => {
                return Err(invalid(format!(
                    "the sandbox reaches destinations by name or loopback address; {host} is \
                     neither"
                )));
            },
            Err(_) => {
                let next =
                    Ipv4Addr::new(127, 1, 0, u8::try_from(named.len() + 1).unwrap_or(u8::MAX));
                *named.entry(host).or_insert(next)
            },
        };
        routes.push(Route {
            inside: SocketAddrV4::new(ip, destination.port),
            host: host.to_owned(),
            port: destination.port,
        });
    }
    if named.is_empty() {
        return Ok((routes, None));
    }
    let mut hosts = String::new();
    if !named.contains_key("localhost") {
        hosts.push_str("127.0.0.1 localhost\n");
    }
    for (name, ip) in named {
        hosts.push_str(&format!("{ip} {name}\n"));
    }
    Ok((routes, Some(hosts)))
}

fn ruleset(policy: &SandboxPolicy, spec: &ProcessSpec) -> io::Result<Ruleset> {
    let abi = landlock::abi().ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))?;
    let rules = Ruleset::new(abi)?;
    match &policy.readable_roots {
        ReadScope::Everything => rules.allow(Path::new("/"), landlock::READ)?,
        ReadScope::Roots(roots) => {
            for system in SYSTEM_READ {
                rules.allow(Path::new(system), landlock::READ)?;
            }
            for root in roots {
                rules.allow(root.as_path(), landlock::READ)?;
            }
            let program = Path::new(&spec.program);
            if program.is_absolute() {
                rules.allow(program, landlock::READ_FILE | landlock::EXECUTE)?;
            }
        },
    }
    for root in &policy.writable_roots {
        rules.allow(root.as_path(), rules.all())?;
    }
    for device in DEVICES {
        let rights =
            landlock::READ_FILE | landlock::WRITE_FILE | (rules.all() & landlock::IOCTL_DEV);
        rules.allow(Path::new(device), rights)?;
    }
    Ok(rules)
}

fn hosts_file(contents: &str) -> io::Result<PathBuf> {
    let path = std::env::temp_dir().join(format!(
        "systemprompt-sandbox-hosts-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::write(&path, contents)?;
    Ok(path)
}

fn spawn_error(error: io::Error, spec: &ProcessSpec) -> EnvironmentError {
    match error.raw_os_error() {
        Some(libc::EPERM | libc::ENOSPC | libc::EUSERS) => {
            EnvironmentError::Unavailable(ModeUnavailable::NoSandboxBackend)
        },
        Some(libc::EACCES) => AbsolutePath::try_new(host::settle(Path::new(&spec.program))).map_or(
            EnvironmentError::Io(error),
            |path| {
                EnvironmentError::Denied(SandboxDenial {
                    needed: PolicyWidening::Path {
                        path,
                        access: PathAccess::Read,
                    },
                })
            },
        ),
        _ => EnvironmentError::Io(error),
    }
}

pub(in crate::environment::sandbox) fn launch(
    policy: &SandboxPolicy,
    spec: &ProcessSpec,
    leaf: Option<&CgroupLeaf>,
) -> Result<ConfinedProcess, EnvironmentError> {
    let runtime = tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
    let (routes, hosts) = plan_routes(policy)?;
    let rules = ruleset(policy, spec)?;
    let hosts = hosts.as_deref().map(hosts_file).transpose()?;
    let (ours, theirs) = setup::socket_pair()?;
    let inside: Vec<SocketAddrV4> = routes.iter().map(|route| route.inside).collect();
    let mut prepared = Setup::new(
        hosts.as_deref(),
        &inside,
        std::os::fd::AsRawFd::as_raw_fd(&theirs),
        policy.process,
        &Confinement {
            ruleset: rules.raw(),
            cgroup_procs: leaf.map(CgroupLeaf::procs),
        },
    )?;

    let mut command = host::command(spec);
    command.env_clear();
    for name in &policy.environment.pass_through {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    if let Some(home) = policy.writable_roots.first() {
        command.env("HOME", home.as_path());
    }
    command.env(MARKER, "1");
    command.envs(spec.env.iter().map(|(name, value)| (name, value)));
    pre_exec(&mut command, move || prepared.run());

    let spawned = command.spawn();
    if let Some(file) = &hosts
        && let Err(error) = std::fs::remove_file(file)
    {
        tracing::debug!(error = %error, "the sandbox name file was not removed");
    }
    drop(theirs);
    drop(rules);
    let child = spawned.map_err(|error| spawn_error(error, spec))?;
    let listeners = setup::receive_fds(&ours, routes.len())?;
    let relays = routes
        .into_iter()
        .zip(listeners)
        .map(|(route, listener)| relay::start(&runtime, listener, route.host, route.port))
        .collect::<io::Result<Vec<_>>>()?;
    tracing::debug!(
        program = ?spec.program,
        relays = relays.len(),
        "started a confined process"
    );
    Ok(ConfinedProcess::new(child, relays))
}

#[expect(
    unsafe_code,
    reason = "pre_exec is an unsafe fn; the closure it runs only makes system calls on memory \
              prepared before the fork"
)]
fn pre_exec<F>(command: &mut tokio::process::Command, setup: F)
where
    F: FnMut() -> io::Result<()> + Send + Sync + 'static,
{
    // SAFETY: the closure runs between fork and exec in a single-threaded
    // child and neither allocates nor takes a lock (see `setup`).
    unsafe {
        command.pre_exec(setup);
    }
}
