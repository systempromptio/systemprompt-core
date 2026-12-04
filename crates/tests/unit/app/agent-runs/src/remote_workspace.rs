//! What a `Remote` session leaves on disk once its role has ended: a
//! checkout's patch and nothing of its workspace; the data root only while the
//! role's credentials are still live. And the session's paths are settled to
//! their real location before the role starts, so a storage path reached
//! through a symlink does not refuse the launch.

use systemprompt_agent_runs::remote::{SessionDirs, leave_changes};
use systemprompt_models::sessions::{RepositoryCheckout, WorkspaceSource};

use crate::remote::checked_out;

fn checkout() -> WorkspaceSource {
    WorkspaceSource::RepositoryCheckout(RepositoryCheckout {
        repository: "https://example.com/repo.git".to_owned(),
        git_ref: "main".to_owned(),
    })
}

#[tokio::test]
async fn a_finished_checkout_leaves_its_patch_and_no_workspace() {
    let (_dir, dirs) = checked_out().await;
    std::fs::create_dir_all(&dirs.data).unwrap();
    std::fs::write(dirs.workspace.join("README"), "two\n").unwrap();

    leave_changes(&dirs, &checkout(), true).await;

    let patch = std::fs::read_to_string(dirs.patch()).expect("the patch is left");
    assert!(patch.contains("+two"), "{patch}");
    assert!(!dirs.workspace.exists(), "the workspace is removed");
    assert!(!dirs.base.exists(), "the private base is removed");
    assert!(!dirs.data.exists(), "a revoked role's data root is removed");
}

#[tokio::test]
async fn an_unrevoked_role_keeps_its_data_root_but_not_its_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = SessionDirs::under(dir.path().join("session"));
    std::fs::create_dir_all(&dirs.workspace).unwrap();
    std::fs::create_dir_all(&dirs.data).unwrap();
    std::fs::write(dirs.workspace.join("scratch"), "x").unwrap();

    leave_changes(&dirs, &WorkspaceSource::None, false).await;

    assert!(!dirs.workspace.exists(), "the scratch workspace is removed");
    assert!(dirs.data.exists(), "the data root is kept for the sweep");
}

#[tokio::test]
async fn a_checkout_whose_patch_fails_keeps_its_workspace_for_the_sweep() {
    let dir = tempfile::tempdir().unwrap();
    let dirs = SessionDirs::under(dir.path().join("session"));
    std::fs::create_dir_all(&dirs.workspace).unwrap();
    std::fs::write(dirs.workspace.join("work"), "x").unwrap();

    leave_changes(&dirs, &checkout(), true).await;

    assert!(!dirs.patch().exists());
    assert!(
        dirs.workspace.join("work").exists(),
        "changes that could not be left are not thrown away at once"
    );
}

#[cfg(unix)]
#[test]
fn a_session_under_a_symlinked_storage_path_is_named_by_its_real_path() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real-storage");
    std::fs::create_dir_all(&real).unwrap();
    let link = dir.path().join("linked-storage");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let named = SessionDirs::under(link.join("remote-sessions").join("ctx"));
    std::fs::create_dir_all(&named.root).unwrap();

    let settled = named.settled().expect("the session root settles");

    let real = std::fs::canonicalize(&real).unwrap();
    assert!(
        settled.root.starts_with(&real),
        "{}",
        settled.root.display()
    );
    for path in [
        &settled.root,
        &settled.workspace,
        &settled.data,
        &settled.base,
    ] {
        let mut walked = std::path::PathBuf::new();
        for component in path.components() {
            walked.push(component);
            if walked.exists() {
                assert!(
                    !std::fs::symlink_metadata(&walked)
                        .unwrap()
                        .file_type()
                        .is_symlink(),
                    "{} is a symlink",
                    walked.display()
                );
            }
        }
    }
    assert_eq!(settled.workspace, settled.root.join("workspace"));
    assert_eq!(settled.data, settled.root.join("data"));
}
