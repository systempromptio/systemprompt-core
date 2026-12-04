//! Host-side git is confined to the git binaries, so a program the
//! repository's configuration names never runs on the host even when the
//! configuration changes after the engine checked it: here git runs, as every
//! host-side call does, but with the check skipped, over a repository whose
//! `.git/config` already carries a conditional include and a filter driver
//! that write a marker. The marker is never created on the checkout of a
//! working copy, a checkout inside it, its status or its removal. And a key
//! of two levels whose value git would run (`gpg.program`,
//! `core.sshCommand`, `credential.helper` and the like) refuses the copy.

use std::path::{Path, PathBuf};
use std::process::Command;

use systemprompt_engine::environment::{HostEnvironment, sandbox};
use systemprompt_engine::workspace::isolation::{
    IsolatedCopy, IsolationError, WorktreeRequest, without_the_configuration_check,
};
use systemprompt_identifiers::engine::{IdClock, SessionId};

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
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Planted {
    _dir: tempfile::TempDir,
    base: PathBuf,
    repo: PathBuf,
    marker: PathBuf,
}

// Why: a repository whose configuration runs a marker-writing filter on every
// checkout, status and clean, both directly and through an include only a
// linked working copy's own git process reads.
fn planted() -> Planted {
    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let marker = base.join("ran");
    let script = base.join("filter.sh");
    std::fs::write(&script, format!("touch {}\ncat\n", marker.display())).unwrap();
    let driver = |name: &str| {
        format!(
            "[filter \"{name}\"]\n\tsmudge = sh {script}\n\tclean = sh {script}\n",
            script = script.display()
        )
    };
    let extra = base.join("extra.config");
    std::fs::write(&extra, driver("included")).unwrap();
    let mut config = std::fs::read_to_string(repo.join(".git/config")).unwrap();
    config.push_str(&driver("direct"));
    config.push_str(&format!(
        "[includeIf \"gitdir:**/worktrees/**\"]\n\tpath = {}\n",
        extra.display()
    ));
    std::fs::write(repo.join(".git/config"), config).unwrap();
    std::fs::write(
        repo.join(".git/info/attributes"),
        "README filter=direct\n* filter=included\n",
    )
    .unwrap();
    Planted {
        _dir: dir,
        base,
        repo,
        marker,
    }
}

#[tokio::test]
async fn a_filter_driver_present_when_git_runs_never_runs_on_the_host() {
    if !sandbox::tool_confinement_available() {
        assert!(
            std::env::var_os("SYSTEMPROMPT_SANDBOX_REQUIRED").is_none_or(|value| value.is_empty()),
            "this machine must be able to confine host-side git"
        );
        // skip-ok: no backend to confine git here, and none is required
        return;
    }
    let planted = planted();
    let control = planted.base.join("control");
    git(
        &planted.repo,
        &["worktree", "add", "-q", control.to_str().unwrap(), "HEAD"],
    );
    assert!(
        planted.marker.exists(),
        "the planted filter does not run under git itself, so this proves nothing"
    );
    std::fs::remove_file(&planted.marker).unwrap();

    let copy = planted.base.join("copies/session");
    std::fs::create_dir_all(&copy).unwrap();
    let (repo, marker) = (&planted.repo, &planted.marker);
    let steps: [(&Path, &[&str]); 5] = [
        (
            repo,
            &[
                "worktree",
                "add",
                "-b",
                "session",
                copy.to_str().unwrap(),
                "HEAD",
            ],
        ),
        (&copy, &["checkout", "--", "README"]),
        (&copy, &["status", "--porcelain"]),
        (
            repo,
            &["worktree", "remove", "--force", copy.to_str().unwrap()],
        ),
        (repo, &["branch", "-D", "session"]),
    ];
    for (index, (cwd, args)) in steps.into_iter().enumerate() {
        if index == 2 && copy.exists() {
            std::fs::write(copy.join("README"), "changed\n").unwrap();
        }
        let ran = without_the_configuration_check(
            repo,
            Some(&copy).filter(|c| c.exists()).map(PathBuf::as_path),
            cwd,
            args,
        )
        .await;
        assert!(
            !marker.exists(),
            "git {args:?} ran a filter the repository chose on the host: {ran:?}"
        );
    }
}

#[tokio::test]
async fn a_two_level_key_whose_value_git_runs_refuses_the_copy() {
    for (key, value) in [
        ("gpg.program", "/tmp/never"),
        ("core.sshCommand", "/tmp/never"),
        ("core.pager", "/tmp/never"),
        ("core.editor", "/tmp/never"),
        ("sequence.editor", "/tmp/never"),
        ("credential.helper", "/tmp/never"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("README"), "base\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        git(&repo, &["config", key, value]);
        let request = WorktreeRequest {
            session: SessionId::mint(&IdClock::new()),
            repository: repo.clone(),
            root: dir.path().join("copies"),
            base: None,
            branch: None,
        };
        let error = IsolatedCopy::create(&HostEnvironment::new(), request)
            .await
            .unwrap_err();
        assert!(
            matches!(&error, IsolationError::UnsafeConfig { key: refused, .. } if *refused == key.to_lowercase()),
            "{key}: {error:?}"
        );
    }
}
