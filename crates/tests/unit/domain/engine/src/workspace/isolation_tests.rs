//! Isolated working copies against real temporary git repositories.

use std::path::{Path, PathBuf};
use std::process::Command;

use systemprompt_engine::environment::HostEnvironment;
use systemprompt_engine::workspace::isolation::{
    BranchName, Cleanup, IsolatedCopy, IsolationError, IsolationRefused, NotARepository,
    WorkspaceIsolation, WorktreeRequest, required_isolation,
};
use systemprompt_identifiers::engine::{IdClock, SessionId};
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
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
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

struct Repo {
    _dirs: (TempDir, TempDir),
    path: PathBuf,
    root: PathBuf,
}

fn repo() -> Repo {
    let repo = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = repo.path().to_path_buf();
    git(&path, &["init", "-q"]);
    std::fs::write(path.join("README"), "base\n").unwrap();
    git(&path, &["add", "."]);
    git(&path, &["commit", "-q", "-m", "base"]);
    Repo {
        root: root.path().to_path_buf(),
        path,
        _dirs: (repo, root),
    }
}

async fn copy(repo: &Repo, clock: &IdClock) -> IsolatedCopy {
    IsolatedCopy::create(
        &HostEnvironment::new(),
        WorktreeRequest {
            session: SessionId::mint(clock),
            repository: repo.path.clone(),
            root: repo.root.clone(),
            base: None,
            branch: None,
        },
    )
    .await
    .unwrap()
}

fn commit_in(copy: &IsolatedCopy, name: &str) {
    std::fs::write(copy.path.join(name), "work\n").unwrap();
    git(&copy.path, &["add", "."]);
    git(&copy.path, &["commit", "-q", "-m", name]);
}

#[tokio::test]
async fn two_copies_do_not_see_each_others_changes() {
    let repo = repo();
    let clock = IdClock::new();
    let (a, b) = (copy(&repo, &clock).await, copy(&repo, &clock).await);
    assert_ne!(a.path, b.path);
    assert_ne!(a.branch, b.branch);
    assert_eq!(a.base.name, "main");
    std::fs::write(a.path.join("draft"), "a\n").unwrap();
    commit_in(&a, "committed");
    assert!(!b.path.join("draft").exists());
    assert!(!b.path.join("committed").exists());
    assert!(!repo.path.join("committed").exists());
    assert_eq!(git(&b.path, &["rev-parse", "HEAD"]), b.base.commit);
    assert_eq!(
        git(&b.path, &["branch", "--show-current"]),
        b.branch.as_str()
    );
}

#[tokio::test]
async fn cleanup_is_refused_while_the_branch_holds_unpushed_commits() {
    let repo = repo();
    let copy = copy(&repo, &IdClock::new()).await;
    commit_in(&copy, "unpushed");
    let err = copy
        .remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
        .unwrap_err();
    let IsolationError::CleanupRefused { held, path } = err else {
        panic!("expected a refusal, got {err:?}");
    };
    assert_eq!(path, copy.path);
    assert_eq!(held.unpushed_commits.len(), 1);
    assert!(copy.path.join("unpushed").exists());
}

#[tokio::test]
async fn cleanup_is_refused_while_changes_are_uncommitted() {
    let repo = repo();
    let copy = copy(&repo, &IdClock::new()).await;
    std::fs::write(copy.path.join("loose"), "x\n").unwrap();
    let err = copy
        .remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
        .unwrap_err();
    let IsolationError::CleanupRefused { held, .. } = err else {
        panic!("expected a refusal, got {err:?}");
    };
    assert_eq!(held.uncommitted_paths, vec!["loose".to_owned()]);
}

#[tokio::test]
async fn cleanup_is_allowed_when_nothing_is_held() {
    let repo = repo();
    let copy = copy(&repo, &IdClock::new()).await;
    copy.remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
        .unwrap();
    assert!(!copy.path.exists());
    assert!(git(&repo.path, &["branch", "--list", copy.branch.as_str()]).is_empty());
}

#[tokio::test]
async fn cleanup_is_allowed_once_the_work_is_merged() {
    let repo = repo();
    let copy = copy(&repo, &IdClock::new()).await;
    commit_in(&copy, "merged");
    git(
        &repo.path,
        &["merge", "-q", "--ff-only", copy.branch.as_str()],
    );
    copy.remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
        .unwrap();
    assert!(!copy.path.exists());
}

#[tokio::test]
async fn cleanup_on_confirmation_removes_held_work() {
    let repo = repo();
    let copy = copy(&repo, &IdClock::new()).await;
    commit_in(&copy, "discarded");
    copy.remove(&HostEnvironment::new(), Cleanup::Confirmed)
        .await
        .unwrap();
    assert!(!copy.path.exists());
    assert!(git(&repo.path, &["branch", "--list", copy.branch.as_str()]).is_empty());
}

#[tokio::test]
async fn a_directory_outside_a_repository_is_refused_with_its_reason() {
    let plain = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let request = |repository: PathBuf| WorktreeRequest {
        session: SessionId::mint(&IdClock::new()),
        repository,
        root: root.path().to_path_buf(),
        base: None,
        branch: None,
    };
    let env = HostEnvironment::new();
    let err = IsolatedCopy::create(&env, request(plain.path().to_path_buf()))
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        IsolationError::NotARepository {
            reason: NotARepository::NoRepository { .. },
            ..
        }
    ));
    let missing = plain.path().join("absent");
    let err = IsolatedCopy::create(&env, request(missing))
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        IsolationError::NotARepository {
            reason: NotARepository::Missing,
            ..
        }
    ));
}

#[test]
fn a_second_writer_on_a_repository_gets_its_own_copy() {
    let first = SessionId::mint(&IdClock::new());
    let writers = [first.clone()];
    assert_eq!(
        required_isolation(None, true, true, &[]),
        Ok(WorkspaceIsolation::Shared)
    );
    assert_eq!(
        required_isolation(None, true, true, &writers),
        Ok(WorkspaceIsolation::Worktree)
    );
    assert_eq!(
        required_isolation(None, false, true, &writers),
        Ok(WorkspaceIsolation::Shared)
    );
    assert_eq!(
        required_isolation(Some(WorkspaceIsolation::Shared), true, true, &writers),
        Err(IsolationRefused::SharedWhileWriting {
            active: first.clone()
        })
    );
    assert_eq!(
        required_isolation(None, true, false, &writers),
        Err(IsolationRefused::SecondWriterOutsideRepository { active: first })
    );
    assert_eq!(
        required_isolation(Some(WorkspaceIsolation::Worktree), true, false, &[]),
        Err(IsolationRefused::WorktreeUnavailable)
    );
}

#[test]
fn branch_names_are_validated() {
    assert!(BranchName::parse("session/abc-1").is_ok());
    for bad in ["", "-x", "a..b", "a b", "x.lock", "a/"] {
        assert!(BranchName::parse(bad).is_err(), "{bad:?}");
    }
}

#[cfg(unix)]
fn plant_hooks(repo: &Repo, marker: &Path) {
    let hooks = repo.path.join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let script = format!("#!/bin/sh\necho ran >> '{}'\n", marker.display());
    for hook in ["post-checkout", "reference-transaction", "pre-auto-gc"] {
        let path = hooks.join(hook);
        std::fs::write(&path, &script).unwrap();
        let made = Command::new("chmod").arg("+x").arg(&path).status().unwrap();
        assert!(made.success());
    }
    let monitor = repo.root.join("fsmonitor.sh");
    std::fs::write(&monitor, &script).unwrap();
    let made = Command::new("chmod")
        .arg("+x")
        .arg(&monitor)
        .status()
        .unwrap();
    assert!(made.success());
    git(
        &repo.path,
        &["config", "core.fsmonitor", monitor.to_str().unwrap()],
    );
}

#[cfg(unix)]
#[tokio::test]
async fn hooks_and_the_fsmonitor_in_the_repository_never_run() {
    let repo = repo();
    let marker = repo.root.join("hook-ran");
    plant_hooks(&repo, &marker);
    git(&repo.path, &["checkout", "-q", "-b", "control"]);
    assert!(marker.exists(), "the planted hooks do not run at all");
    std::fs::remove_file(&marker).unwrap();

    let copy = copy(&repo, &IdClock::new()).await;
    copy.held_work(&HostEnvironment::new()).await.unwrap();
    copy.remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
        .unwrap();

    assert!(!copy.path.exists());
    assert!(!marker.exists(), "a repository hook ran");
}

#[tokio::test]
async fn cleanup_is_refused_while_ignored_files_would_be_deleted() {
    let repo = repo();
    std::fs::write(repo.path.join(".gitignore"), "*.env\n").unwrap();
    git(&repo.path, &["add", "."]);
    git(&repo.path, &["commit", "-q", "-m", "ignore"]);
    let copy = copy(&repo, &IdClock::new()).await;
    std::fs::write(copy.path.join("local.env"), "SECRET=1\n").unwrap();

    let err = copy
        .remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
        .unwrap_err();

    let IsolationError::CleanupRefused { held, .. } = err else {
        panic!("expected a refusal, got {err:?}");
    };
    assert_eq!(held.uncommitted_paths, vec!["local.env".to_owned()]);
    assert!(copy.path.join("local.env").exists());
}

#[tokio::test]
async fn a_base_git_would_read_as_an_option_is_refused() {
    let repo = repo();
    let planted = repo.root.join("planted");
    let request = WorktreeRequest {
        session: SessionId::mint(&IdClock::new()),
        repository: repo.path.clone(),
        root: repo.root.clone(),
        base: Some(format!("--output={}", planted.display())),
        branch: None,
    };

    let err = IsolatedCopy::create(&HostEnvironment::new(), request)
        .await
        .unwrap_err();

    assert!(matches!(err, IsolationError::InvalidBase { .. }), "{err:?}");
    assert!(!planted.exists());
}
