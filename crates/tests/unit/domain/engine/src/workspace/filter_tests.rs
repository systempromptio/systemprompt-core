//! A repository's own configuration never makes the engine run a program on
//! the host when it runs git over it: a filter driver in the repository's
//! configuration is overridden on the checkout, the status and the removal
//! of a working copy, and a configuration git would read differently in the
//! checkout's own process (an include, a conditional include on the
//! working copy's git directory or branch, a per-working-copy file) or a
//! driver no override can neutralise refuses the working copy before git
//! checks anything out.

use std::path::{Path, PathBuf};
use std::process::Command;

use systemprompt_engine::environment::HostEnvironment;
use systemprompt_engine::workspace::isolation::{
    Cleanup, IsolatedCopy, IsolationError, WorktreeRequest,
};
use systemprompt_identifiers::engine::{IdClock, SessionId};

fn git(dir: &Path, args: &[&str]) {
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
}

struct Planted {
    dir: tempfile::TempDir,
    repo: PathBuf,
    marker: PathBuf,
}

fn repository() -> Planted {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let marker = dir.path().join("filtered");
    std::fs::write(repo.join(".git/info/attributes"), "* filter=planted\n").unwrap();
    Planted { dir, repo, marker }
}

fn driver_file(planted: &Planted) -> PathBuf {
    let marker = planted.marker.display().to_string().replace('\\', "/");
    let command = format!("sh -c 'touch {marker}; cat'");
    let extra = planted.dir.path().join("extra.config");
    let text = format!(
        "[filter \"planted\"]\n\tsmudge = \"{command}\"\n\tclean = \"{command}\"\n\trequired = true\n"
    );
    std::fs::write(&extra, text).unwrap();
    extra
}

fn copy_request(planted: &Planted) -> WorktreeRequest {
    WorktreeRequest {
        session: SessionId::mint(&IdClock::new()),
        repository: planted.repo.clone(),
        root: planted.dir.path().join("copies"),
        base: None,
        branch: None,
    }
}

// Why: proves the planted driver is live: plain git, with the same config,
// runs it on a checkout of a linked working copy.
fn git_itself_runs_it(planted: &Planted) {
    let control = planted.dir.path().join("control");
    git(
        &planted.repo,
        &["worktree", "add", "-q", control.to_str().unwrap(), "HEAD"],
    );
    assert!(
        planted.marker.exists(),
        "the planted filter does not run under git itself, so this proves nothing"
    );
    std::fs::remove_file(&planted.marker).unwrap();
}

async fn refused(planted: &Planted, key: &str) {
    let error = IsolatedCopy::create(&HostEnvironment::new(), copy_request(planted))
        .await
        .unwrap_err();
    assert!(
        matches!(&error, IsolationError::UnsafeConfig { key: refused, .. } if refused.starts_with(key)),
        "{error:?}"
    );
    assert!(
        !planted.marker.exists(),
        "a filter driver the repository configured ran on the host"
    );
    assert!(
        !planted
            .dir
            .path()
            .join("copies")
            .read_dir()
            .is_ok_and(|mut d| d.next().is_some())
    );
}

#[tokio::test]
async fn a_filter_driver_in_the_repositorys_config_never_runs() {
    let planted = repository();
    let marker = planted.marker.display().to_string().replace('\\', "/");
    let command = format!("sh -c 'touch {marker}; cat'");
    for key in ["smudge", "clean"] {
        git(
            &planted.repo,
            &["config", &format!("filter.planted.{key}"), &command],
        );
    }
    git(
        &planted.repo,
        &["config", "filter.planted.required", "true"],
    );
    git_itself_runs_it(&planted);
    let copy = IsolatedCopy::create(&HostEnvironment::new(), copy_request(&planted))
        .await
        .unwrap();
    assert!(copy.path.join("README").exists());
    std::fs::write(copy.path.join("README"), "changed\n").unwrap();
    let held = copy.held_work(&HostEnvironment::new()).await.unwrap();
    assert!(!held.is_empty());
    copy.remove(&HostEnvironment::new(), Cleanup::Confirmed)
        .await
        .unwrap();
    assert!(
        !planted.marker.exists(),
        "a filter driver the repository configured ran on the host"
    );
}

#[tokio::test]
async fn a_filter_driver_in_an_included_config_refuses_the_copy() {
    let planted = repository();
    let extra = driver_file(&planted);
    git(
        &planted.repo,
        &["config", "include.path", extra.to_str().unwrap()],
    );
    git_itself_runs_it(&planted);
    refused(&planted, "include.path").await;
}

#[tokio::test]
async fn a_filter_driver_included_only_for_linked_working_copies_never_runs() {
    let planted = repository();
    let extra = driver_file(&planted);
    git(
        &planted.repo,
        &[
            "config",
            "includeIf.gitdir:**/worktrees/**.path",
            extra.to_str().unwrap(),
        ],
    );
    git_itself_runs_it(&planted);
    refused(&planted, "includeif.gitdir:").await;
}

#[tokio::test]
async fn a_filter_driver_included_only_on_a_session_branch_never_runs() {
    let planted = repository();
    let extra = driver_file(&planted);
    for branch in ["onbranch:session/**", "onbranch:**"] {
        git(
            &planted.repo,
            &[
                "config",
                "--add",
                &format!("includeIf.{branch}.path"),
                extra.to_str().unwrap(),
            ],
        );
    }
    refused(&planted, "includeif.onbranch:").await;
}

#[tokio::test]
async fn a_per_working_copy_configuration_refuses_the_copy() {
    let planted = repository();
    git(
        &planted.repo,
        &["config", "extensions.worktreeConfig", "true"],
    );
    refused(&planted, "extensions.worktreeconfig").await;
}

#[tokio::test]
async fn a_diff_or_merge_driver_or_a_trace_target_refuses_the_copy() {
    for (key, value) in [
        ("diff.planted.textconv", "sh -c 'touch /tmp/never'"),
        ("merge.planted.driver", "sh -c 'touch /tmp/never'"),
        ("trace2.eventTarget", "/tmp/never"),
        ("gpg.ssh.program", "/tmp/never"),
    ] {
        let planted = repository();
        git(&planted.repo, &["config", key, value]);
        refused(&planted, &key.to_lowercase()[..key.find('.').unwrap_or(0)]).await;
    }
}

// Why: every host-side git call of a working copy goes through the one
// hardened helper; no other file under these trees names git as a program.
#[test]
fn only_the_hardened_helper_starts_git() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../domain/engine/src");
    let mut offenders = Vec::new();
    for tree in ["workspace/isolation", "run/start", "run/launcher"] {
        let mut stack = vec![src.join(tree)];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let starts = text.contains("OsString::from(\"git\")")
                    || text.contains("Command::new(\"git\")")
                    || text.contains("program: \"git\"");
                if starts && !path.ends_with("workspace/isolation/git.rs") {
                    offenders.push(path);
                }
            }
        }
    }
    assert!(
        src.join("workspace/isolation/git.rs").exists(),
        "{}",
        src.display()
    );
    assert!(
        offenders.is_empty(),
        "git started outside the helper: {offenders:?}"
    );
}
