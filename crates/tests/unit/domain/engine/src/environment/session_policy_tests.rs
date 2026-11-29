use serde_json::json;
use systemprompt_engine::environment::{
    AbsolutePath, InstanceSandboxCeiling, NetworkDestination, NetworkPolicy, PACKAGE_REGISTRIES,
    PathAccess, PolicyWidening, ReadScope, SandboxDenial, SandboxPolicy, SandboxPreset,
    SessionSandboxPolicy, WideningRefused, package_registries, widening_request,
};
use systemprompt_identifiers::{CallId, ContextId};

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

fn ceiling() -> InstanceSandboxCeiling {
    InstanceSandboxCeiling {
        max_writable: vec![abs("/work"), abs("/srv/cache")],
        max_readable: ReadScope::Roots(vec![abs("/usr")]),
        destinations: vec![dest("registry.npmjs.org")],
    }
}

fn session(id: &ContextId) -> SessionSandboxPolicy {
    SessionSandboxPolicy::new(
        id.clone(),
        SandboxPolicy::preset(
            SandboxPreset::Workspace,
            abs("/work"),
            dest("instance.example"),
        ),
    )
}

fn call() -> CallId {
    CallId::try_new("call-1").expect("call id")
}

#[test]
fn a_denial_becomes_a_request_for_its_session() {
    let denial = SandboxDenial {
        needed: PolicyWidening::Destination(dest("registry.npmjs.org")),
    };
    let a = ContextId::generate();
    let request = widening_request(&denial, a.clone(), call());
    assert_eq!(request.widening, denial.needed);
    assert_eq!(request.context_id, a);
}

#[test]
fn a_widening_within_the_ceiling_applies_to_one_session() {
    let a = ContextId::generate();
    let mut first = session(&a);
    let second = session(&ContextId::generate());
    let denial = SandboxDenial {
        needed: PolicyWidening::Path {
            path: abs("/srv/cache/npm"),
            access: PathAccess::Write,
        },
    };
    let request = widening_request(&denial, a, call());
    first
        .apply(&request, &ceiling())
        .expect("within the ceiling");
    assert_eq!(
        first.current().writable_roots,
        vec![abs("/work"), abs("/srv/cache/npm")]
    );
    assert_eq!(first.initial().writable_roots, vec![abs("/work")]);
    assert_eq!(first.granted(), [denial.needed]);
    assert_eq!(second.current(), second.initial());
}

#[test]
fn a_request_for_another_session_is_refused() {
    let mut first = session(&ContextId::generate());
    let denial = SandboxDenial {
        needed: PolicyWidening::Destination(dest("registry.npmjs.org")),
    };
    let request = widening_request(&denial, ContextId::generate(), call());
    let before = first.clone();
    assert!(matches!(
        first.apply(&request, &ceiling()),
        Err(WideningRefused::OtherSession { .. })
    ));
    assert_eq!(first, before);
}

#[test]
fn a_widening_beyond_the_ceiling_is_refused() {
    let a = ContextId::generate();
    let mut first = session(&a);
    let before = first.clone();
    for needed in [
        PolicyWidening::Destination(dest("evil.example")),
        PolicyWidening::Path {
            path: abs("/etc"),
            access: PathAccess::Write,
        },
    ] {
        let request = widening_request(&SandboxDenial { needed }, a.clone(), call());
        assert!(matches!(
            first.apply(&request, &ceiling()),
            Err(WideningRefused::Exceeds(_))
        ));
    }
    assert_eq!(first, before);
    assert!(
        ceiling()
            .admits(&PolicyWidening::Destination(dest("evil.example")))
            .is_err()
    );
}

#[test]
fn the_registries_preset_admits_every_listed_registry() {
    let policy = SandboxPolicy::preset(
        SandboxPreset::WorkspaceWithRegistries,
        abs("/work"),
        dest("instance.example"),
    );
    let NetworkPolicy::Allowlist(list) = &policy.network else {
        panic!("an allowlist");
    };
    assert_eq!(list[0], dest("instance.example"));
    assert_eq!(list[1..], package_registries()[..]);
    assert_eq!(package_registries().len(), PACKAGE_REGISTRIES.len());
    let plain = SandboxPolicy::preset(
        SandboxPreset::Workspace,
        abs("/work"),
        dest("instance.example"),
    );
    assert_eq!(
        plain.network,
        NetworkPolicy::Allowlist(vec![dest("instance.example")])
    );
}

#[test]
fn presets_round_trip_through_serde() {
    for preset in SandboxPreset::ALL {
        let text = serde_json::to_value(preset).expect("serialise");
        let back: SandboxPreset = serde_json::from_value(text).expect("deserialise");
        assert_eq!(back, preset);
        let policy = SandboxPolicy::preset(preset, abs("/work"), dest("instance.example"));
        let text = serde_json::to_string(&policy).expect("serialise");
        let back: SandboxPolicy = serde_json::from_str(&text).expect("deserialise");
        assert_eq!(back, policy);
    }
    assert_eq!(
        serde_json::to_value(SandboxPreset::WorkspaceWithRegistries).expect("serialise"),
        json!("workspace_with_registries")
    );
}
