//! What the launcher believes at a launch: never a record's initial policy
//! it did not rebuild itself, and never a path that resolves elsewhere than
//! it did when it was checked.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::Value;
use systemprompt_engine::environment::{
    AbsolutePath, PathAccess, PolicyWidening, ProcessSpec, WidenPolicyRequest,
};
use systemprompt_engine::run::ProcessConfinement;
use systemprompt_engine::run::launcher::{LaunchRefused, Launcher};
use systemprompt_identifiers::{CallId, ContextId};

use super::{ceiling, settings};

fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn write_to(context: &ContextId, path: &Path) -> WidenPolicyRequest {
    WidenPolicyRequest {
        context_id: context.clone(),
        call_id: CallId::new("call_1"),
        widening: PolicyWidening::Path {
            path: AbsolutePath::try_new(path.to_path_buf()).unwrap(),
            access: PathAccess::Write,
        },
    }
}

#[test]
fn a_record_whose_initial_policy_was_rewritten_is_refused_at_the_next_launch() {
    let (_dir, root) = root();
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let launch = launcher.begin(&workspace, &settings(Vec::new())).unwrap();
    let file = launcher
        .dir()
        .join("records")
        .join(format!("{}.json", launch.context_id.as_str()));
    let mut record: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    record["initial"]["writable_roots"] = serde_json::json!(["/"]);
    std::fs::write(&file, serde_json::to_vec(&record).unwrap()).unwrap();

    let refused = launcher
        .confinement(&launch.context_id, &workspace, &settings(Vec::new()))
        .unwrap_err();

    assert!(
        matches!(refused, LaunchRefused::RecordChanged { .. }),
        "{refused:?}"
    );
}

#[test]
fn a_widening_through_a_symlink_is_settled_before_the_ceiling_admits_it() {
    let (_dir, root) = root();
    let (workspace, scratch, beyond) = (
        root.join("workspace"),
        root.join("scratch"),
        root.join("beyond"),
    );
    for made in [&workspace, &scratch, &beyond] {
        std::fs::create_dir_all(made).unwrap();
    }
    symlink(&beyond, scratch.join("link")).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let launch = launcher
        .begin(&workspace, &settings(vec![scratch.clone()]))
        .unwrap();
    let context = launch.context_id;

    let raw = launcher.grant(
        &context,
        write_to(&context, &scratch.join("link").join("x")),
        &ceiling(vec![scratch.clone()]),
    );
    let settled = launcher.grant(
        &context,
        Launcher::settle_request(&write_to(&context, &scratch.join("link").join("x"))),
        &ceiling(vec![scratch.clone()]),
    );

    assert!(
        raw.is_err(),
        "a path through a symlink was recorded unsettled"
    );
    assert!(
        matches!(settled, Err(LaunchRefused::Exceeds(_))),
        "{settled:?}"
    );
    assert!(launcher.record(&context).unwrap().granted.is_empty());
}

#[tokio::test]
async fn a_root_swapped_for_a_symlink_after_it_was_checked_launches_nothing() {
    let (_dir, root) = root();
    let (workspace, elsewhere) = (root.join("workspace"), root.join("elsewhere"));
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let launch = launcher.begin(&workspace, &settings(Vec::new())).unwrap();
    let confinement = ProcessConfinement {
        context_id: launch.context_id.clone(),
        initial: launch.initial.clone(),
        ceiling: launch.ceiling.clone(),
        granted: Vec::new(),
    };
    std::fs::remove_dir(&workspace).unwrap();
    symlink(&elsewhere, &workspace).unwrap();

    let launched = launcher.launch(
        &confinement,
        &ProcessSpec {
            program: "/bin/true".into(),
            args: Vec::new(),
            cwd: root.clone(),
            env: Vec::new(),
        },
    );

    assert!(
        matches!(launched, Err(LaunchRefused::Moved { .. })),
        "{:?}",
        launched.map(|_| ())
    );
}

#[test]
fn the_runtimes_state_lies_outside_the_workspace_and_the_launchers_store() {
    let (_dir, root) = root();
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let launcher = Launcher::open(&root.join("data")).unwrap();
    let launch = launcher.begin(&workspace, &settings(Vec::new())).unwrap();

    let state = launcher.state(&launch.context_id);

    assert!(!state.starts_with(&workspace), "{}", state.display());
    assert!(!state.starts_with(launcher.dir()), "{}", state.display());
    assert!(!launcher.dir().starts_with(&state));
}
