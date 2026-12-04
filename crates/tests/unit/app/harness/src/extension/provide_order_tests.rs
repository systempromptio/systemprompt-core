//! A provide fn runs after the provide fns of the members it depends on.

use std::sync::Arc;

use systemprompt_harness::contract::{
    Dependencies, DeviceContributions, SpExtension, SpExtensions,
};
use systemprompt_harness::extension::ExtensionMetadata;

use crate::extension::support::{context, id};

struct Provided;

struct SawDependency(bool);

struct Dependency;

impl SpExtension for Dependency {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(id("zeta"), "zeta").with_priority(10)
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        c.provide(|_| Ok(Arc::new(Provided)));
    }
}

struct Dependent;

impl SpExtension for Dependent {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(id("alpha"), "alpha")
            .with_priority(900)
            .depends_on(id("zeta"))
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        c.provide(|resolved| {
            let seen = resolved.get_arc::<Provided>().is_ok();
            Ok(Arc::new(SawDependency(seen)))
        });
    }
}

#[test]
fn a_dependency_provides_before_a_higher_priority_dependent() {
    let linked: [Arc<dyn SpExtension>; 2] = [Arc::new(Dependent), Arc::new(Dependency)];
    let extensions = SpExtensions::from_extensions(linked).unwrap();
    let resolved: Vec<_> = extensions
        .entries()
        .iter()
        .map(|entry| entry.metadata.id.as_str())
        .collect();
    assert_eq!(resolved, ["alpha", "zeta"]);
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path());
    let deps = extensions.assemble(&ctx, Dependencies::new()).unwrap();
    let saw = deps.get_arc::<SawDependency>().unwrap();
    assert!(saw.0, "the dependent provided before its dependency");
}
