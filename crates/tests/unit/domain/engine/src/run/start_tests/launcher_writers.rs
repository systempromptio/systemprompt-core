//! One live sandboxed run writes in a repository at a time: the launcher,
//! outside the sandbox, holds the repository's writer slot for the run.

use std::path::Path;
use std::process::Command;

use systemprompt_engine::run::launcher::{LaunchRefused, Launcher};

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

// Why: a process another test forks while the slot is held keeps a copy of
// its descriptor until that child execs or ends, so the release is waited
// for, briefly.
fn released(launcher: &Launcher, workspace: &Path) -> Result<(), LaunchRefused> {
    let mut last = Ok(());
    for _ in 0..50 {
        match launcher.take_writer(workspace) {
            Ok(_slot) => return Ok(()),
            Err(error) => last = Err(error),
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    last
}

#[test]
fn a_second_sandboxed_writer_of_one_repository_is_refused_until_the_first_ends() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("sub/file"), "x\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let linked = root.join("linked");
    git(
        &repo,
        &["worktree", "add", "-q", linked.to_str().unwrap(), "HEAD"],
    );
    let first = Launcher::open(&root.join("data")).unwrap();
    let second = Launcher::open(&root.join("data")).unwrap();

    let held = first.take_writer(&repo).unwrap();
    let nested = second.take_writer(&repo.join("sub")).unwrap_err();
    let through_copy = second.take_writer(&linked).unwrap_err();
    drop(held);
    let after = released(&second, &repo.join("sub"));

    for refused in [nested, through_copy] {
        assert!(
            matches!(&refused, LaunchRefused::SecondWriter { repository } if repository.ends_with(".git")),
            "{refused:?}"
        );
    }
    assert!(after.is_ok(), "{after:?}");
}
