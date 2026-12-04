//! One live writer, confined or not, writes in a directory tree at a time:
//! the launcher, outside the sandbox, holds the settled workspace's slot in
//! the user's writer registry for the run. The key is the workspace
//! directory's identity, so rearranging `.git` inside it neither moves nor
//! collides it, nested workspaces collide, and a crashed holder's slot is
//! free to the next taker. A run's runtime state is owner-only and removed
//! when the run ends.

use std::path::{Path, PathBuf};
use std::process::Command;

use systemprompt_engine::run::launcher::{LaunchRefused, Launcher};
use systemprompt_engine::workspace::isolation::WriterRegistry;

const HOLDER: &str = "SYSTEMPROMPT_TEST_REGISTRY_HOLDER";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    registry: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = systemprompt_engine::environment::host::settle(dir.path());
        let registry = root.join("registry");
        Self {
            _dir: dir,
            root,
            registry,
        }
    }

    fn launcher(&self) -> Launcher {
        let registry = WriterRegistry::at(&self.registry).unwrap();
        Launcher::open_with(&self.root.join("data"), registry).unwrap()
    }

    fn repository(&self, name: &str) -> PathBuf {
        let repo = self.root.join(name);
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("sub/file"), "x\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        repo
    }
}

fn second_writer(refused: &Result<impl std::fmt::Debug, LaunchRefused>, at: &Path) {
    assert!(
        matches!(refused, Err(LaunchRefused::SecondWriter { repository }) if repository == at),
        "{refused:?}"
    );
}

// Why: a process another test forks while a slot is held keeps a copy of its
// descriptor until that child execs, so a release is waited for, briefly.
fn taken(launcher: &Launcher, workspace: &Path) -> bool {
    (0..50).any(|_| {
        let ok = launcher.take_writer(workspace).is_ok();
        if !ok {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        ok
    })
}

#[test]
fn a_second_sandboxed_writer_of_one_workspace_is_refused_until_the_first_ends() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo");
    let (first, second) = (fixture.launcher(), fixture.launcher());

    let held = first.take_writer(&repo).unwrap();
    second_writer(&second.take_writer(&repo), &repo);
    second_writer(&second.take_writer(&repo.join("sub")), &repo);
    drop(held);

    assert!(taken(&second, &repo.join("sub")));
}

#[test]
fn a_workspace_holding_a_live_writers_workspace_is_refused() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo");
    let (first, second) = (fixture.launcher(), fixture.launcher());

    let _held = first.take_writer(&repo.join("sub")).unwrap();

    second_writer(&second.take_writer(&repo), &repo);
    assert!(
        second.take_writer(&fixture.repository("other")).is_ok(),
        "a disjoint workspace collided"
    );
}

#[test]
fn moving_git_or_planting_a_gitdir_file_does_not_move_the_key() {
    let fixture = Fixture::new();
    let repo = fixture.repository("repo");
    let (first, second) = (fixture.launcher(), fixture.launcher());
    let _held = first.take_writer(&repo).unwrap();

    std::fs::rename(repo.join(".git"), repo.join(".git2")).unwrap();
    std::fs::write(repo.join(".git"), "gitdir: .git2\n").unwrap();
    second_writer(&second.take_writer(&repo), &repo);

    std::fs::create_dir_all(repo.join("sub/.git")).unwrap();
    second_writer(&second.take_writer(&repo.join("sub")), &repo);
}

#[test]
fn a_planted_commondir_neither_dodges_nor_collides() {
    let fixture = Fixture::new();
    let (one, two) = (fixture.repository("one"), fixture.repository("two"));
    let (first, second) = (fixture.launcher(), fixture.launcher());
    let _held = first.take_writer(&one).unwrap();

    std::fs::rename(two.join(".git"), two.join(".gitx")).unwrap();
    std::fs::write(two.join(".git"), "gitdir: .gitx\n").unwrap();
    std::fs::write(
        two.join(".gitx/commondir"),
        one.join(".git").to_str().unwrap(),
    )
    .unwrap();

    assert!(
        second.take_writer(&two).is_ok(),
        "a commondir pointing at another repository collided with its writer"
    );
    second_writer(&second.take_writer(&one), &one);
}

// Why: the holder is this test binary run again, which takes the slot, says so
// and waits to be killed.
#[test]
fn a_crashed_holders_slot_is_taken_by_the_next_writer() {
    if let Some(given) = std::env::var_os(HOLDER) {
        let given = PathBuf::from(given);
        let registry = WriterRegistry::at(&given.join("registry")).unwrap();
        let launcher = Launcher::open_with(&given.join("data"), registry).unwrap();
        let _held = launcher.take_writer(&given.join("repo")).unwrap();
        println!("held");
        std::thread::sleep(std::time::Duration::from_secs(120));
        // skip-ok: this is the holder copy, killed before it gets here
        return;
    }
    let fixture = Fixture::new();
    let repo = fixture.repository("repo");
    let name = concat!(
        module_path!(),
        "::a_crashed_holders_slot_is_taken_by_the_next_writer"
    );
    let name = name.split_once("::").map_or(name, |(_, rest)| rest);
    let mut holder = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env(HOLDER, &fixture.root)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = std::io::BufReader::new(holder.stdout.take().unwrap());
    let mut line = String::new();
    while !line.contains("held") {
        line.clear();
        let read = std::io::BufRead::read_line(&mut out, &mut line).unwrap();
        assert!(read > 0, "the holder ended before it held the slot");
    }
    let launcher = fixture.launcher();
    second_writer(&launcher.take_writer(&repo), &repo);

    holder.kill().unwrap();
    holder.wait().unwrap();

    assert!(
        taken(&launcher, &repo),
        "the crashed holder's slot was never freed"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_runs_state_is_owner_only_and_removed_when_it_ends() {
    use std::os::unix::fs::PermissionsExt as _;

    use systemprompt_engine::environment::{
        EnvironmentError, InstanceSandboxCeiling, NetworkDestination, ProcessSpec, ReadScope,
        SandboxPreset,
    };
    use systemprompt_engine::run::SandboxSettings;

    let fixture = Fixture::new();
    let workspace = fixture.root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let launcher = fixture.launcher();
    let settings = SandboxSettings {
        preset: SandboxPreset::Workspace,
        instance: NetworkDestination {
            host: "127.0.0.1".to_owned(),
            port: 9,
        },
        ceiling: InstanceSandboxCeiling {
            max_writable: Vec::new(),
            max_readable: ReadScope::Everything,
            destinations: Vec::new(),
        },
    };
    let launch = launcher.begin(&workspace, &settings).unwrap();
    let confinement = launcher
        .confinement(&launch.context_id, &workspace, &settings)
        .unwrap();
    let spec = ProcessSpec {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), "true".into()],
        cwd: workspace.clone(),
        env: Vec::new(),
    };
    match launcher.launch(&confinement, &spec) {
        Ok(mut process) => {
            process.wait().await.unwrap();
        },
        Err(LaunchRefused::Launch(EnvironmentError::Unavailable(_))) => {
            assert!(std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none());
            // skip-ok: no sandbox backend on this machine, and none is required
            return;
        },
        Err(error) => panic!("{error:?}"),
    }
    let state = launcher.state(&launch.context_id);
    for dir in [state.as_path(), state.parent().unwrap()] {
        let mode = std::fs::metadata(dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{} is {mode:o}", dir.display());
    }

    launcher.end(&launch.context_id).unwrap();

    assert!(!state.exists(), "the ended run's state was kept");
}
