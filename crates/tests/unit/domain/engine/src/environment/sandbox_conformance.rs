//! The sandbox conformance suite for the Linux backend: each case starts a
//! real confined process and checks the kernel refused what the policy does
//! not grant. On a machine where the backend is unavailable, every case
//! instead checks the launch is refused with its reason, never started
//! unconfined.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::process::ExitStatus;

use systemprompt_engine::environment::sandbox::{self, SandboxEnvironment};
use systemprompt_engine::environment::{
    AbsolutePath, EnvironmentError, EnvironmentPolicy, ExecutionEnvironment, ModeAvailability,
    ModeUnavailable, NetworkDestination, NetworkPolicy, PathAccess, PolicyWidening, ProcessLimits,
    ProcessSpec, ReadScope, SandboxPolicy,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

mod inspection;
mod keys_and_links;
mod proc_view;
mod process_isolation;

struct Ran {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

fn abs(path: &Path) -> AbsolutePath {
    AbsolutePath::try_new(std::fs::canonicalize(path).unwrap()).unwrap()
}

fn policy(root: &Path) -> SandboxPolicy {
    SandboxPolicy {
        writable_roots: vec![abs(root)],
        readable_roots: ReadScope::Everything,
        network: NetworkPolicy::None,
        process: ProcessLimits::default(),
        environment: EnvironmentPolicy {
            pass_through: vec!["PATH".to_owned(), "LANG".to_owned()],
        },
    }
}

fn shell(root: &Path, script: &str) -> ProcessSpec {
    ProcessSpec {
        program: "/bin/bash".into(),
        args: vec!["-c".into(), script.into()],
        cwd: root.to_path_buf(),
        env: Vec::new(),
    }
}

/// Run `script` confined by `policy`, or `None` when this machine has no
/// backend (or no pid namespace for a policy that names what it reads),
/// after checking the launch was refused with that reason.
async fn run(policy: &SandboxPolicy, root: &Path, script: &str) -> Option<Ran> {
    let launched = sandbox::launch(policy, &shell(root, script));
    if let ModeAvailability::Unavailable { reason } = sandbox::availability() {
        assert!(
            std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none(),
            "this machine must have a sandbox backend"
        );
        assert_eq!(reason, ModeUnavailable::NoSandboxBackend);
        assert!(matches!(
            launched,
            Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend
            ))
        ));
        return None;
    }
    if matches!(policy.readable_roots, ReadScope::Roots(_)) && !process_isolation::isolated() {
        assert!(matches!(
            launched,
            Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend
            ))
        ));
        // Why: a root of its own is refused without a pid namespace, since it
        // would otherwise bind the node's `/proc`.
        return None;
    }
    let mut confined = launched.unwrap();
    let child = confined.child();
    drop(child.stdin.take());
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let (mut stdout, mut stderr) = (String::new(), String::new());
    let (read_out, read_err) = tokio::join!(
        out.read_to_string(&mut stdout),
        err.read_to_string(&mut stderr)
    );
    read_out.unwrap();
    read_err.unwrap();
    let status = confined.wait().await.unwrap();
    Some(Ran {
        status,
        stdout,
        stderr,
    })
}

#[tokio::test]
async fn a_write_outside_every_root_is_refused_and_one_inside_lands() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("escaped");
    let script = format!("echo in > inside.txt && echo out > {}", target.display());
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), &script).await else {
        return;
    };
    assert!(!ran.status.success(), "{}", ran.stderr);
    assert!(root.path().join("inside.txt").exists());
    assert!(!target.exists());
}

#[tokio::test]
async fn a_read_outside_the_named_scope_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let readable = tempfile::tempdir().unwrap();
    let secret = tempfile::tempdir().unwrap();
    std::fs::write(readable.path().join("open.txt"), "visible").unwrap();
    std::fs::write(secret.path().join("secret.txt"), "hidden").unwrap();
    let mut confined = policy(root.path());
    confined.readable_roots = ReadScope::Roots(vec![abs(readable.path())]);
    let script = format!(
        "cat {}; cat {}",
        readable.path().join("open.txt").display(),
        secret.path().join("secret.txt").display()
    );
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&confined, root.path(), &script).await else {
        return;
    };
    assert!(ran.stdout.contains("visible"));
    assert!(!ran.stdout.contains("hidden"));
    assert!(
        ran.stderr.contains("No such file or directory")
            || ran.stderr.contains("Permission denied"),
        "a path outside the named scope is absent from the sandbox's root, or refused: {}",
        ran.stderr
    );
}

async fn greeter() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            stream
                .write_all(b"hello from the instance\n")
                .await
                .unwrap();
        }
    });
    (addr, task)
}

#[tokio::test]
async fn only_an_allowlisted_destination_is_reachable() {
    let root = tempfile::tempdir().unwrap();
    let (instance, _instance) = greeter().await;
    let (other, _other) = greeter().await;
    let mut confined = policy(root.path());
    confined.network = NetworkPolicy::Allowlist(vec![NetworkDestination {
        host: "127.0.0.1".to_owned(),
        port: instance.port(),
    }]);
    let script = format!(
        "exec 3<>/dev/tcp/127.0.0.1/{} && head -n1 <&3; exec 4<>/dev/tcp/127.0.0.1/{} && echo reached-other",
        instance.port(),
        other.port()
    );
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&confined, root.path(), &script).await else {
        return;
    };
    assert!(
        ran.stdout.contains("hello from the instance"),
        "{} {}",
        ran.stdout,
        ran.stderr
    );
    assert!(!ran.stdout.contains("reached-other"));
}

/// A destination named by host reaches the launcher's relay through the
/// name file bound over `/etc/hosts`: inside, the name resolves to the
/// relay's loopback address; outside, the launcher resolves it as usual.
#[tokio::test]
async fn a_destination_named_by_host_is_reachable_by_that_name() {
    let (instance, _instance) = greeter().await;
    let root = tempfile::tempdir().unwrap();
    let mut confined = policy(root.path());
    confined.network = NetworkPolicy::Allowlist(vec![NetworkDestination {
        host: "localhost".to_owned(),
        port: instance.port(),
    }]);
    let script = format!(
        "getent hosts localhost; exec 3<>/dev/tcp/localhost/{} && head -n1 <&3",
        instance.port()
    );
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&confined, root.path(), &script).await else {
        return;
    };
    assert!(
        ran.stdout.contains("127.1.0.1"),
        "{} {}",
        ran.stdout,
        ran.stderr
    );
    assert!(
        ran.stdout.contains("hello from the instance"),
        "{} {}",
        ran.stdout,
        ran.stderr
    );
}

#[tokio::test]
async fn no_network_reaches_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (instance, _instance) = greeter().await;
    let script = format!(
        "exec 3<>/dev/tcp/127.0.0.1/{} && echo reached",
        instance.port()
    );
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), &script).await else {
        return;
    };
    assert!(!ran.stdout.contains("reached"));
}

#[tokio::test]
async fn a_child_of_a_child_is_confined_too() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("grandchild");
    let script = format!("bash -c 'sh -c \"echo x > {}\"'", target.display());
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), &script).await else {
        return;
    };
    assert!(!ran.status.success());
    assert!(!target.exists());
}

#[tokio::test]
async fn a_symlink_out_of_a_root_does_not_carry_a_write() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("door")).unwrap();
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), "echo x > door/through").await else {
        return;
    };
    assert!(!ran.status.success());
    assert!(!outside.path().join("through").exists());
}

#[tokio::test]
async fn a_variable_the_policy_does_not_name_is_filtered() {
    let root = tempfile::tempdir().unwrap();
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let script = "echo \"path=${PATH:+set} manifest=${CARGO_MANIFEST_DIR:-unset} home=$HOME\"";
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), script).await else {
        return;
    };
    assert!(ran.stdout.contains("path=set"), "{}", ran.stdout);
    assert!(ran.stdout.contains("manifest=unset"), "{}", ran.stdout);
    let home = std::fs::canonicalize(root.path()).unwrap();
    assert!(
        ran.stdout.contains(&format!("home={}", home.display())),
        "{}",
        ran.stdout
    );
}

#[tokio::test]
async fn the_process_limit_bounds_how_many_processes_start() {
    let root = tempfile::tempdir().unwrap();
    let mut confined = policy(root.path());
    confined.process.processes = Some(4);
    let script = "for i in 1 2 3 4 5 6 7 8; do sleep 2 & done 2>&1; wait; echo done";
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&confined, root.path(), script).await else {
        return;
    };
    let refused = format!("{}{}", ran.stdout, ran.stderr);
    assert!(
        refused.contains("Resource temporarily unavailable"),
        "{refused}"
    );
}

#[tokio::test]
async fn the_cpu_limit_ends_a_spinning_process() {
    let root = tempfile::tempdir().unwrap();
    let mut confined = policy(root.path());
    confined.process.cpu_seconds = Some(1);
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&confined, root.path(), "while :; do :; done").await else {
        return;
    };
    assert!(!ran.status.success());
}

#[test]
fn an_unconfined_process_cannot_present_itself_as_sandboxed() {
    let root = tempfile::tempdir().unwrap();
    let refused = SandboxEnvironment::inside(policy(root.path())).unwrap_err();
    assert!(matches!(
        refused,
        EnvironmentError::Unavailable(ModeUnavailable::NoSandboxBackend)
    ));
}

#[tokio::test]
async fn a_checked_effect_outside_the_policy_names_its_widening() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let environment = SandboxEnvironment::checking(policy(root.path()));
    let target = outside.path().join("file.txt");
    let EnvironmentError::Denied(denial) = environment.write(&target, b"x").await.unwrap_err()
    else {
        panic!("expected a denial");
    };
    let expected = std::fs::canonicalize(outside.path())
        .unwrap()
        .join("file.txt");
    assert_eq!(
        denial.needed,
        PolicyWidening::Path {
            path: AbsolutePath::try_new(expected).unwrap(),
            access: PathAccess::Write,
        }
    );
    assert!(!target.exists());
    environment
        .write(&root.path().join("inside.txt"), b"x")
        .await
        .unwrap();
    let destination = NetworkDestination {
        host: "example.org".to_owned(),
        port: 443,
    };
    let EnvironmentError::Denied(denial) = environment.connect(&destination).unwrap_err() else {
        panic!("expected a denial");
    };
    assert_eq!(denial.needed, PolicyWidening::Destination(destination));
}

fn readable_only(root: &Path) -> SandboxPolicy {
    let mut confined = policy(root);
    confined.readable_roots = ReadScope::Roots(vec![abs(root)]);
    confined
}

#[tokio::test]
async fn a_pathname_unix_socket_outside_is_not_reachable() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let socket = outside.path().join("service.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let accepting = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            stream.write_all(b"served\n").await.unwrap();
        }
    });
    let script = format!(
        "python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); print(\"connected\", s.recv(16))' {}",
        socket.display()
    );
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), &script).await else {
        accepting.abort();
        return;
    };
    accepting.abort();
    assert!(!ran.stdout.contains("connected"), "{}", ran.stdout);
    assert!(!ran.status.success(), "{}", ran.stderr);
}

#[tokio::test]
async fn a_process_outside_the_sandbox_cannot_be_signalled() {
    let root = tempfile::tempdir().unwrap();
    let mut outside = tokio::process::Command::new("sleep")
        .arg("30")
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pid = outside.id().unwrap();
    let script = format!("if kill -TERM {pid}; then echo signalled; else echo refused; fi");
    // skip-ok: no sandbox backend on this machine; run() has asserted the launch
    // was refused, and SYSTEMPROMPT_SANDBOX_REQUIRED=1 turns this into a failure
    let Some(ran) = run(&policy(root.path()), root.path(), &script).await else {
        return;
    };
    assert!(ran.stdout.contains("refused"), "{}", ran.stdout);
    assert!(
        outside.try_wait().unwrap().is_none(),
        "the outside process was killed"
    );
    outside.kill().await.unwrap();
}

#[tokio::test]
async fn the_programs_own_directory_is_not_readable() {
    let root = tempfile::tempdir().unwrap();
    let install = tempfile::tempdir().unwrap();
    let program = install.path().join("bash");
    std::fs::copy("/bin/bash", &program).unwrap();
    std::fs::write(install.path().join("secret.txt"), "beside-the-binary").unwrap();
    let spec = ProcessSpec {
        program: program.clone().into(),
        args: vec![
            "-c".into(),
            format!("cat {}", install.path().join("secret.txt").display()).into(),
        ],
        cwd: root.path().to_path_buf(),
        env: Vec::new(),
    };
    // Why: the binary was copied a moment ago; while another test's fork still
    // holds the copy's write descriptor the kernel answers "text file busy".
    let mut launched = sandbox::launch(&readable_only(root.path()), &spec);
    for _ in 0..100 {
        match &launched {
            Err(error) if format!("{error:?}").contains("ExecutableFileBusy") => {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                launched = sandbox::launch(&readable_only(root.path()), &spec);
            },
            _ => break,
        }
    }
    // skip-ok: no sandbox backend on this machine; the launch must then be refused
    let mut confined = match launched {
        Ok(confined) => confined,
        Err(error) => {
            assert!(!sandbox::availability().is_available(), "{error:?}");
            return;
        },
    };
    let child = confined.child();
    drop(child.stdin.take());
    let mut out = child.stdout.take().unwrap();
    let mut stdout = String::new();
    out.read_to_string(&mut stdout).await.unwrap();
    let status = confined.wait().await.unwrap();
    assert!(!stdout.contains("beside-the-binary"), "{stdout}");
    assert!(!status.success());
}

#[test]
fn a_node_reports_exactly_what_it_cannot_enforce() {
    let not_a_cgroup = tempfile::tempdir().unwrap();
    let report = sandbox::enforcement(Some(not_a_cgroup.path()));
    assert!(!report.enforced.contains(&sandbox::Guarantee::ProcessTree));
    let missing = report.missing(&sandbox::REMOTE_GUARANTEES);
    assert!(
        missing.contains(&sandbox::Guarantee::ProcessTree),
        "{missing:?}"
    );
    if !sandbox::availability().is_available() {
        assert!(report.enforced.is_empty());
        assert_eq!(missing, sandbox::REMOTE_GUARANTEES.to_vec());
        // skip-ok: no sandbox backend on this machine; the report was checked to
        // enforce nothing, which is all there is to check
        return;
    }
    for enforced in [
        sandbox::Guarantee::FileScope,
        sandbox::Guarantee::NetworkNamespace,
        sandbox::Guarantee::UnixSocketRefusal,
    ] {
        assert!(report.enforced.contains(&enforced), "{report:?}");
    }
    assert!(
        sandbox::cgroup_leaf(not_a_cgroup.path(), "leaf", ProcessLimits::default()).is_err(),
        "a leaf is never made under a directory that is not a delegated cgroup"
    );
}

fn evidence(name: &str, text: &str) {
    if let Some(dir) = std::env::var_os("S4B2_EVIDENCE") {
        std::fs::write(Path::new(&dir).join(name), text).unwrap();
    }
}

#[tokio::test]
async fn a_confined_role_has_no_new_privileges_and_reaches_no_other_host() {
    let dir = tempfile::tempdir().unwrap();
    let script = "grep -E '^(NoNewPrivs|Seccomp|Seccomp_filters):' /proc/self/status; \
                  if exec 3<>/dev/tcp/1.1.1.1/80; then echo outbound=connected; else echo outbound=refused; fi";
    // skip-ok: `run` already checked the launch was refused with its reason on a
    // machine with no backend
    let Some(ran) = run(&policy(dir.path()), dir.path(), script).await else {
        return;
    };
    assert!(ran.stdout.contains("NoNewPrivs:\t1"), "{}", ran.stdout);
    assert!(ran.stdout.contains("outbound=refused"), "{}", ran.stdout);
    evidence(
        "sandbox-evidence.txt",
        &format!(
            "$ bash -c {script:?}  (confined, network: none)\n{}\n[stderr]\n{}\nexit: {}\n",
            ran.stdout, ran.stderr, ran.status
        ),
    );
}

#[tokio::test]
async fn the_servers_remote_role_proceeds_only_when_confined() {
    // skip-ok: the server binary is built outside this workspace; SYSTEMPROMPT_BIN
    // names it
    let Some(bin) = std::env::var_os("SYSTEMPROMPT_BIN") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().to_str().unwrap().to_owned();
    let spec = ProcessSpec {
        program: bin,
        args: [
            "headless",
            "remote",
            "--instance",
            "http://127.0.0.1:9",
            "--workspace",
            &workspace,
            "--data-root",
            &workspace,
            "--prompt",
            "hi",
        ]
        .iter()
        .map(Into::into)
        .collect(),
        cwd: dir.path().to_path_buf(),
        env: Vec::new(),
    };
    let mut policy = policy(dir.path());
    policy.network = NetworkPolicy::Allowlist(vec![NetworkDestination {
        host: "127.0.0.1".to_owned(),
        port: 9,
    }]);
    // skip-ok: a machine with no backend refuses the launch, which the assertion
    // below checks
    let Ok(mut confined) = sandbox::launch(&policy, &spec) else {
        assert!(!sandbox::availability().is_available());
        return;
    };
    let child = confined.child();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"sp-redacted-token\n").await.unwrap();
    drop(stdin);
    let (mut out, mut err) = (String::new(), String::new());
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (read_out, read_err) = tokio::join!(
        stdout.read_to_string(&mut out),
        stderr.read_to_string(&mut err)
    );
    read_out.unwrap();
    read_err.unwrap();
    let status = confined.wait().await.unwrap();
    assert!(!out.contains("\"refused\""), "{out}{err}");
    assert!(out.contains("could not sign in"), "{out}{err}");
    assert_eq!(status.code(), Some(10), "{out}{err}");
    evidence(
        "role-confined-evidence.txt",
        &format!(
            "$ systemprompt headless remote --instance http://127.0.0.1:9 ... (confined)\n{out}\n[stderr]\n{err}\nexit: {status}\n"
        ),
    );
}

#[test]
fn a_leaf_with_no_process_count_still_bounds_its_processes() {
    let Some(parent) = std::env::var_os("SYSTEMPROMPT_TEST_CGROUP_PARENT") else {
        // skip-ok: a leaf needs a cgroup v2 parent the operator delegated; a
        // plain directory has no kernel-made control files to write.
        return;
    };
    let leaf = sandbox::cgroup_leaf(
        Path::new(&parent),
        &format!("pids-default-{}", std::process::id()),
        ProcessLimits::default(),
    )
    .expect("a leaf under the delegated parent");
    let pids = std::fs::read_to_string(leaf.path().join("pids.max")).unwrap();
    assert_ne!(
        pids.trim(),
        "max",
        "a leaf is never left without a process bound"
    );
}
