//! A git on the search path this user could change is refused before it is
//! ever run: settling it never executes it, `git --exec-path` included.

use std::os::unix::fs::PermissionsExt as _;

use systemprompt_engine::workspace::isolation::{GitUnsettled, settling_git_at};

#[tokio::test]
async fn a_git_this_user_can_change_is_refused_without_running_it() {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let marker = base.join("ran");
    let fake = base.join("git");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\ntouch '{}'\necho /usr/lib/git-core\n",
            marker.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

    let settled = settling_git_at(&fake).await;

    assert!(
        matches!(&settled, Err(GitUnsettled::Writable { path }) if *path == fake),
        "{settled:?}"
    );
    assert!(!marker.exists(), "the user-writable git was run");
}
