//! The launcher's record: where it may live, what a widening needs to be
//! recorded, and what the next launch is confined by.

use std::path::{Path, PathBuf};

use systemprompt_engine::environment::{
    AbsolutePath, PathAccess, PolicyWidening, WidenPolicyRequest,
};
use systemprompt_engine::run::launcher::{LaunchRefused, Launcher};
use systemprompt_identifiers::{CallId, ContextId};

use super::{ceiling, settings};

fn canonical(dir: &tempfile::TempDir) -> PathBuf {
    systemprompt_engine::environment::host::settle(dir.path())
}

fn widening(context: &ContextId, path: &Path) -> WidenPolicyRequest {
    WidenPolicyRequest {
        context_id: context.clone(),
        call_id: CallId::new("call_1"),
        widening: PolicyWidening::Path {
            path: AbsolutePath::try_new(path.to_path_buf()).unwrap(),
            access: PathAccess::Write,
        },
    }
}

fn writable(
    launcher: &Launcher,
    context: &ContextId,
    workspace: &Path,
    current: &[PathBuf],
) -> Vec<PathBuf> {
    launcher
        .policy(context, workspace, &settings(current.to_vec()))
        .unwrap()
        .writable_roots
        .iter()
        .map(|root| root.as_path().to_path_buf())
        .collect()
}

#[test]
fn a_workspace_that_holds_the_launchers_store_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = canonical(&dir);
    let launcher = Launcher::open(&workspace.join("data")).unwrap();

    let refused = launcher
        .begin(&workspace, &settings(Vec::new()))
        .unwrap_err();

    assert!(
        matches!(refused, LaunchRefused::StoreReachable { .. }),
        "{refused:?}"
    );
}

#[test]
fn a_workspace_inside_the_launchers_store_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(&dir);
    let launcher = Launcher::open(&root).unwrap();
    let inside = launcher.dir().join("records");
    std::fs::create_dir_all(&inside).unwrap();

    let refused = launcher.begin(&inside, &settings(Vec::new())).unwrap_err();

    assert!(
        matches!(refused, LaunchRefused::StoreReachable { .. }),
        "{refused:?}"
    );
}

#[test]
fn a_widening_is_recorded_only_within_the_current_ceiling_and_widens_the_next_launch() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(&dir);
    let (workspace, scratch) = (root.join("workspace"), root.join("scratch"));
    std::fs::create_dir_all(&workspace).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let launch = launcher
        .begin(&workspace, &settings(vec![scratch.clone()]))
        .unwrap();
    let context = launch.context_id.clone();

    let above = launcher
        .grant(
            &context,
            widening(&context, &root.join("elsewhere")),
            &ceiling(vec![scratch.clone()]),
        )
        .unwrap_err();
    let lowered = launcher
        .grant(
            &context,
            widening(&context, &scratch.join("a")),
            &ceiling(Vec::new()),
        )
        .unwrap_err();
    let other = ContextId::generate();
    let foreign = launcher
        .grant(
            &context,
            widening(&other, &scratch.join("a")),
            &ceiling(vec![scratch.clone()]),
        )
        .unwrap_err();
    launcher
        .grant(
            &context,
            widening(&context, &scratch.join("a")),
            &ceiling(vec![scratch.clone()]),
        )
        .unwrap();

    for refused in [above, lowered] {
        assert!(matches!(refused, LaunchRefused::Exceeds(_)), "{refused:?}");
    }
    assert!(matches!(foreign, LaunchRefused::Widening(_)), "{foreign:?}");
    assert_eq!(launcher.record(&context).unwrap().granted.len(), 1);
    assert_eq!(
        writable(
            &launcher,
            &context,
            &workspace,
            std::slice::from_ref(&scratch)
        ),
        vec![workspace.clone(), scratch.join("a")]
    );
    assert_eq!(
        writable(&launcher, &context, &workspace, &[]),
        vec![workspace.clone()]
    );
}

#[test]
fn a_fork_is_a_new_context_with_no_grants() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(&dir);
    let (workspace, scratch) = (root.join("workspace"), root.join("scratch"));
    std::fs::create_dir_all(&workspace).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let launch = launcher
        .begin(&workspace, &settings(vec![scratch.clone()]))
        .unwrap();
    let context = launch.context_id.clone();
    launcher
        .grant(
            &context,
            widening(&context, &scratch.join("a")),
            &ceiling(vec![scratch.clone()]),
        )
        .unwrap();

    let fork = launcher.fork(&context).unwrap();

    assert_ne!(fork.context_id, context);
    assert!(fork.granted.is_empty());
    assert_eq!(fork.initial, launch.initial);
    assert_eq!(fork.mode, launch.mode);
}

#[test]
fn a_record_another_process_rewrote_for_another_context_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(&dir);
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let first = launcher.begin(&workspace, &settings(Vec::new())).unwrap();
    let second = launcher.begin(&workspace, &settings(Vec::new())).unwrap();
    let records = launcher.dir().join("records");
    std::fs::copy(
        records.join(format!("{}.json", second.context_id.as_str())),
        records.join(format!("{}.json", first.context_id.as_str())),
    )
    .unwrap();

    let refused = launcher.record(&first.context_id).unwrap_err();

    assert!(
        matches!(refused, LaunchRefused::OtherContext { .. }),
        "{refused:?}"
    );
}
