//! Where host-side git cannot be confined, the check that a confined session
//! wrote the repository also looks at its common git directory: a linked
//! working copy outside a marked root whose common `.git` is inside it is
//! marked. And a gitdir file naming a directory that is neither a recorded
//! working copy nor inside a repository holding it is refused, so it never
//! makes another of the user's paths readable, nor is a `.git` that is a
//! symlink.

use std::path::Path;
use std::process::Command;

use systemprompt_engine::workspace::isolation::{
    IsolationError, WriterRegistry, written_by_a_confined_session,
};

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

#[test]
fn a_linked_copy_whose_common_git_is_in_a_marked_root_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let registry = WriterRegistry::at(&base.join("registry")).unwrap();
    let root = base.join("marked");
    let main = root.join("main");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q"]);
    std::fs::write(main.join("README"), "base\n").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "base"]);
    drop(registry.take(&root, true).unwrap());
    let outside = base.join("outside");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "away",
            outside.to_str().unwrap(),
        ],
    );
    let other = base.join("other");
    std::fs::create_dir(&other).unwrap();
    git(&other, &["init", "-q"]);

    assert_eq!(
        written_by_a_confined_session(&registry, &outside).unwrap(),
        Some(root)
    );
    assert_eq!(
        written_by_a_confined_session(&registry, &other).unwrap(),
        None
    );
}

#[test]
fn a_gitdir_file_naming_an_unrelated_directory_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let registry = WriterRegistry::at(&base.join("registry")).unwrap();
    let secret = base.join("secret");
    let tree = base.join("tree");
    std::fs::create_dir(&secret).unwrap();
    std::fs::create_dir(&tree).unwrap();
    std::fs::write(tree.join(".git"), format!("gitdir: {}\n", secret.display())).unwrap();

    let read = written_by_a_confined_session(&registry, &tree);

    assert!(
        matches!(&read, Err(IsolationError::Unconfinable { path, .. }) if *path == tree),
        "{read:?}"
    );
}

#[test]
#[cfg(unix)]
fn a_symlinked_git_directory_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let base = systemprompt_engine::environment::host::settle(dir.path());
    let registry = WriterRegistry::at(&base.join("registry")).unwrap();
    let real = base.join("real");
    std::fs::create_dir(&real).unwrap();
    git(&real, &["init", "-q"]);
    let tree = base.join("tree");
    std::fs::create_dir(&tree).unwrap();
    std::os::unix::fs::symlink(real.join(".git"), tree.join(".git")).unwrap();

    let read = written_by_a_confined_session(&registry, &tree);

    assert!(
        matches!(&read, Err(IsolationError::Unconfinable { path, .. }) if *path == tree),
        "{read:?}"
    );
}
