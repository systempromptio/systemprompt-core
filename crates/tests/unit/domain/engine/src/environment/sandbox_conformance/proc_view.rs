//! What `/proc` shows a confined process. With a pid namespace it lists only
//! the namespace's own processes, its pid 1 is the sandbox's own, and none of
//! the kernel's files are there; without one the node reports the guarantee
//! missing and the host's `/proc` is what the process sees. A process whose
//! policy names what it reads has a root of its own: its mount table lists
//! that root, the system directories, its own roots, its devices and `/proc`,
//! and none of the node's other mounts.

use std::path::Path;

use systemprompt_engine::environment::sandbox::{self, Guarantee};
use systemprompt_engine::environment::{EnvironmentError, ModeAvailability, ModeUnavailable};

use super::process_isolation::isolated;
use super::{evidence, policy, readable_only, run, shell};

const OWN_MOUNTS: [&str; 9] = [
    "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/proc", "/dev",
];

fn mount_points(mountinfo: &str) -> Vec<(String, String)> {
    mountinfo
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let point = fields.get(4)?;
            let separator = fields.iter().position(|field| *field == "-")?;
            let kind = fields.get(separator + 1)?;
            Some(((*point).to_owned(), (*kind).to_owned()))
        })
        .collect()
}

fn reported_missing() -> bool {
    sandbox::enforcement(None)
        .missing(&[Guarantee::ProcessIsolation])
        .contains(&Guarantee::ProcessIsolation)
}

#[tokio::test]
async fn proc_lists_only_the_namespaces_processes_and_its_own_pid_one() {
    let root = tempfile::tempdir().unwrap();
    let script = "echo self=$$; echo pids=$(ls /proc | grep -E '^[0-9]+$' | tr '\\n' ' '); \
                  echo one=$(tr '\\0' ' ' < /proc/1/cmdline)";
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), script).await else {
        return;
    };
    let field = |name: &str| {
        ran.stdout
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let pids: Vec<u32> = field("pids=")
        .split_whitespace()
        .map(|pid| pid.parse().unwrap())
        .collect();
    let own = field("self=").parse::<u32>().unwrap();
    let launcher = std::env::args().next().unwrap();
    evidence(
        "proc-listing.txt",
        &format!("$ ls /proc  (confined)\n{}\n", ran.stdout),
    );
    if !isolated() {
        assert!(reported_missing());
        assert!(pids.contains(&std::process::id()), "{pids:?}");
        // skip-ok: this node gives no pid namespace and reports it missing; the
        // host's processes are visible, which is the documented fallback
        return;
    }
    assert!(pids.contains(&own), "{pids:?}");
    assert!(pids.iter().all(|pid| *pid < 64), "{pids:?}");
    assert!(!pids.contains(&std::process::id()), "{pids:?}");
    // Why: the namespace's first process is the supervisor; a node whose
    // kernel policy lets a process inspect only its descendants hides it from
    // the listing, which shows less, never more. Where it is listed it must
    // be the launcher.
    if pids.contains(&1) {
        assert!(field("one=").starts_with(&launcher), "{}", ran.stdout);
    }
}

#[tokio::test]
async fn the_kernels_own_proc_files_are_not_readable() {
    let root = tempfile::tempdir().unwrap();
    let script = "for f in /proc/cmdline /proc/sys/kernel/hostname /proc/meminfo; do \
                  cat $f >/dev/null 2>&1 && echo read:$f; done; \
                  grep -q '^NoNewPrivs:' /proc/self/status && echo self-status; \
                  readlink /proc/self/exe; \
                  cat /proc/self/mountinfo >/dev/null 2>&1 && echo read:mountinfo";
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), script).await else {
        return;
    };
    let seen = format!("{}{}", ran.stdout, ran.stderr);
    assert!(seen.contains("self-status"), "{seen}");
    assert!(seen.contains("/readlink"), "{seen}");
    if !isolated() {
        assert!(reported_missing());
        assert!(seen.contains("read:/proc/meminfo"), "{seen}");
        // skip-ok: without a pid namespace the host's /proc is read, and the
        // node reports the guarantee missing
        return;
    }
    assert!(!seen.contains("read:/proc/"), "{seen}");
    assert!(seen.contains("read:mountinfo"), "{seen}");
}

#[tokio::test]
async fn a_process_that_reads_named_roots_sees_only_its_own_mounts() {
    let root = tempfile::tempdir().unwrap();
    let Some(ran) = run(
        &readable_only(root.path()),
        root.path(),
        "cat /proc/self/mountinfo",
    )
    .await
    else {
        // skip-ok: no sandbox backend on this machine; run() has asserted the launch
        // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
        return;
    };
    evidence(
        "mountinfo.txt",
        &format!("$ cat /proc/self/mountinfo  (confined)\n{}\n", ran.stdout),
    );
    let points = mount_points(&ran.stdout);
    assert!(!points.is_empty(), "{}{}", ran.stdout, ran.stderr);
    assert!(
        points
            .iter()
            .any(|(point, kind)| point == "/" && kind == "tmpfs"),
        "the root is the sandbox's own: {}",
        ran.stdout
    );
    let own_root = std::fs::canonicalize(root.path()).unwrap();
    let foreign: Vec<&(String, String)> = points
        .iter()
        .filter(|(point, _)| {
            let point = Path::new(point);
            point != Path::new("/")
                && !point.starts_with(&own_root)
                && !OWN_MOUNTS.iter().any(|own| point.starts_with(own))
        })
        .collect();
    assert!(
        foreign.is_empty(),
        "mounts of the node are listed: {foreign:?}"
    );
}

#[tokio::test]
async fn named_roots_without_a_pid_namespace_are_refused_not_given_the_nodes_proc() {
    let root = tempfile::tempdir().unwrap();
    if !matches!(sandbox::availability(), ModeAvailability::Available) || isolated() {
        // skip-ok: the refusal applies only where the backend runs and no pid
        // namespace can be had; elsewhere the mount test above covers the root
        return;
    }
    let launched = sandbox::launch(
        &readable_only(root.path()),
        &shell(root.path(), "cat /proc/self/mountinfo"),
    );
    assert!(matches!(
        launched,
        Err(EnvironmentError::Unavailable(
            ModeUnavailable::NoSandboxBackend
        ))
    ));
}

#[tokio::test]
async fn killing_the_supervisor_at_once_leaves_no_confined_process() {
    let root = tempfile::tempdir().unwrap();
    let token = format!("orphan-check-{}", std::process::id());
    let script = format!("sleep 30; true # {token}");
    if !isolated() {
        // skip-ok: without a pid namespace there is no supervisor to kill
        return;
    }
    for _ in 0..40 {
        let mut confined =
            sandbox::launch(&policy(root.path()), &shell(root.path(), &script)).unwrap();
        confined.child().start_kill().unwrap();
        confined.wait().await.unwrap();
    }
    let mut survivors = Vec::new();
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        survivors = carrying(&token);
        if survivors.is_empty() {
            break;
        }
    }
    for pid in &survivors {
        std::process::Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status()
            .unwrap();
    }
    assert!(
        survivors.is_empty(),
        "confined processes outlived their supervisor: {survivors:?}"
    );
}

fn carrying(token: &str) -> Vec<u32> {
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|line| String::from_utf8_lossy(&line).contains(token))
        })
        .collect()
}
