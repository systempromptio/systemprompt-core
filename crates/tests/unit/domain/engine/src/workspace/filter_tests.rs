//! A repository's own filter drivers never run when the engine runs git over
//! it: not on the checkout of a working copy, not on its status, not on its
//! removal, whether the driver is in the repository's configuration or a
//! file it includes.

use std::path::Path;
use std::process::Command;

use systemprompt_engine::environment::HostEnvironment;
use systemprompt_engine::workspace::isolation::{Cleanup, IsolatedCopy, WorktreeRequest};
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

fn planted(included: bool) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let marker = dir.path().join("filtered");
    let command = format!("sh -c 'touch {}; cat'", marker.display());
    let config = if included {
        let extra = dir.path().join("extra.config");
        let text = format!(
            "[filter \"planted\"]\n\tsmudge = \"{command}\"\n\tclean = \"{command}\"\n\trequired = true\n"
        );
        std::fs::write(&extra, text).unwrap();
        vec![("include.path".to_owned(), extra.display().to_string())]
    } else {
        ["smudge", "clean"]
            .iter()
            .map(|key| (format!("filter.planted.{key}"), command.clone()))
            .chain([("filter.planted.required".to_owned(), "true".to_owned())])
            .collect()
    };
    for (key, value) in config {
        git(&repo, &["config", &key, &value]);
    }
    std::fs::write(repo.join(".git/info/attributes"), "* filter=planted\n").unwrap();
    (dir, marker)
}

async fn neither_runs(included: bool) {
    let (dir, marker) = planted(included);
    let repo = dir.path().join("repo");
    let control = dir.path().join("control");
    git(
        &repo,
        &["worktree", "add", "-q", control.to_str().unwrap(), "HEAD"],
    );
    assert!(
        marker.exists(),
        "the planted filter does not run under git itself, so this proves nothing"
    );
    std::fs::remove_file(&marker).unwrap();

    let copy = IsolatedCopy::create(
        &HostEnvironment::new(),
        WorktreeRequest {
            session: SessionId::mint(&IdClock::new()),
            repository: repo.clone(),
            root: dir.path().join("copies"),
            base: None,
            branch: None,
        },
    )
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
        !marker.exists(),
        "a filter driver the repository configured ran on the host"
    );
}

#[tokio::test]
async fn a_filter_driver_in_the_repositorys_config_never_runs() {
    neither_runs(false).await;
}

#[tokio::test]
async fn a_filter_driver_in_an_included_config_never_runs() {
    neither_runs(true).await;
}
