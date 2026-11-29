//! `sandbox::remove_cgroup_leaf`: a leaf left by a stopped server is found
//! by name and removed, a missing leaf is reported as absent, and a name that
//! could leave the parent is refused.

use systemprompt_engine::environment::sandbox;

#[test]
fn a_missing_leaf_is_reported_absent() {
    let parent = tempfile::tempdir().unwrap();
    assert!(!sandbox::remove_cgroup_leaf(parent.path(), "remote-session-gone").unwrap());
}

#[test]
fn a_leftover_leaf_is_removed() {
    let parent = tempfile::tempdir().unwrap();
    let leaf = parent.path().join("remote-session-left");
    std::fs::create_dir(&leaf).unwrap();
    assert!(sandbox::remove_cgroup_leaf(parent.path(), "remote-session-left").unwrap());
    assert!(!leaf.exists());
}

#[test]
fn a_name_that_leaves_the_parent_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    for name in ["", "../escape", "a/b", ".."] {
        let error = sandbox::remove_cgroup_leaf(parent.path(), name).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput, "{name:?}");
    }
}
