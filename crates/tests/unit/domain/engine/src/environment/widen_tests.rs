use systemprompt_engine::environment::{
    AbsolutePath, InstanceSandboxCeiling, NetworkDestination, NetworkPolicy, PathAccess,
    PolicyWidening, ReadScope, SandboxPolicy, SandboxPreset,
};

// Why: `/work` is not absolute on Windows; a drive prefix makes every path
// here absolute on the host that runs the test.
const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

fn abs(path: &str) -> AbsolutePath {
    AbsolutePath::try_new(format!("{ROOT}{path}")).expect("absolute")
}

fn dest(host: &str) -> NetworkDestination {
    NetworkDestination {
        host: host.to_owned(),
        port: 443,
    }
}

fn policy() -> SandboxPolicy {
    SandboxPolicy::preset(
        SandboxPreset::Workspace,
        abs("/work"),
        dest("instance.example"),
    )
}

fn ceiling() -> InstanceSandboxCeiling {
    InstanceSandboxCeiling {
        max_writable: vec![abs("/work"), abs("/srv/cache")],
        max_readable: ReadScope::Roots(vec![abs("/usr")]),
        destinations: vec![dest("registry.npmjs.org")],
    }
}

fn path(p: &str, access: PathAccess) -> PolicyWidening {
    PolicyWidening::Path {
        path: abs(p),
        access,
    }
}

#[test]
fn a_write_under_the_ceiling_adds_one_root() {
    let before = policy();
    let after = before
        .widen(&path("/srv/cache/npm", PathAccess::Write), &ceiling())
        .expect("within the ceiling");
    assert_eq!(
        after.writable_roots,
        vec![abs("/work"), abs("/srv/cache/npm")]
    );
    assert_eq!(before.writable_roots, vec![abs("/work")]);
}

#[test]
fn a_write_already_covered_changes_nothing() {
    let before = policy();
    let after = before
        .widen(&path("/work/sub", PathAccess::Write), &ceiling())
        .expect("within the ceiling");
    assert_eq!(after, before);
}

#[test]
fn a_write_outside_the_ceiling_is_refused() {
    let widening = path("/etc", PathAccess::Write);
    let err = policy().widen(&widening, &ceiling()).expect_err("exceeds");
    assert_eq!(err.widening, widening);
}

#[test]
fn a_parent_component_never_escapes_a_root() {
    assert!(
        policy()
            .widen(&path("/srv/cache/../../etc", PathAccess::Write), &ceiling())
            .is_err()
    );
    assert!(
        policy()
            .widen(&path("/usr/../etc", PathAccess::Read), &ceiling())
            .is_err()
    );
}

#[test]
fn reads_are_bounded_by_the_readable_ceiling() {
    let mut confined = policy();
    confined.readable_roots = ReadScope::Roots(vec![]);
    let after = confined
        .widen(&path("/usr/lib", PathAccess::Read), &ceiling())
        .expect("within the ceiling");
    assert_eq!(
        after.readable_roots,
        ReadScope::Roots(vec![abs("/usr/lib")])
    );
    assert!(
        confined
            .widen(&path("/home", PathAccess::Read), &ceiling())
            .is_err()
    );
    let unchanged = policy()
        .widen(&path("/usr/lib", PathAccess::Read), &ceiling())
        .expect("within the ceiling");
    assert_eq!(unchanged.readable_roots, ReadScope::Everything);
}

#[test]
fn destinations_must_be_on_the_ceiling() {
    let widening = PolicyWidening::Destination(dest("registry.npmjs.org"));
    let after = policy().widen(&widening, &ceiling()).expect("listed");
    assert_eq!(
        after.network,
        NetworkPolicy::Allowlist(vec![dest("instance.example"), dest("registry.npmjs.org")])
    );
    let again = after.widen(&widening, &ceiling()).expect("listed");
    assert_eq!(again, after);
    assert!(
        policy()
            .widen(
                &PolicyWidening::Destination(dest("evil.example")),
                &ceiling()
            )
            .is_err()
    );
    let mut offline = policy();
    offline.network = NetworkPolicy::None;
    assert_eq!(
        offline
            .widen(&widening, &ceiling())
            .expect("listed")
            .network,
        NetworkPolicy::Allowlist(vec![dest("registry.npmjs.org")])
    );
}
