//! A member the composition removes is still compiled into the binary: it is
//! recorded as unadmitted, so the installer refuses an orphan table takeover
//! of its tables with `OwnerCompiled`.

use systemprompt::reference;
use systemprompt_extension::{ContributionError, Contributions, Extension, ExtensionMetadata};

use crate::probe::build;

const REMOVED: &str = "probe-removed";

struct RemovedProbe;

impl Extension for RemovedProbe {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: REMOVED,
            name: REMOVED,
            version: "0.0.0",
        }
    }

    fn contribute(&self, _c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        Ok(())
    }
}

#[test]
fn a_removed_member_is_recorded_as_compiled_but_unadmitted() {
    let admitted = build(reference().with(RemovedProbe).without::<RemovedProbe>())
        .expect("a removed install member is admitted away");

    assert!(
        admitted
            .built()
            .unadmitted()
            .iter()
            .any(|id| id.as_str() == REMOVED),
        "the removed member is compiled: {:?}",
        admitted.built().unadmitted()
    );
    assert!(
        !admitted
            .built()
            .members()
            .any(|member| member.owner.as_str() == REMOVED),
        "the removed member is not admitted"
    );
}
