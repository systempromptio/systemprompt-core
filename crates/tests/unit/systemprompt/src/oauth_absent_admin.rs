//! The required scheduler's admin sets mount only while the `oauth` member's
//! tokens exist. A composition without `oauth`, once every optional member
//! declaring bearer-authenticated routes is disabled with it, admits with the
//! scheduler and without its admin CLI and services sets, so no admitted route
//! is admin-only; with `oauth` composed both sets are admitted, admin-only,
//! under `RouteCondition::TokenRevocations`.

use systemprompt::{CompositionError, reference};
use systemprompt_extension::router::{ApiBase, BasePath, BaseRef, RouteCondition};
use systemprompt_extension::{Admitted, AuthzPolicy};

use crate::probe::profile;

const CLI: BaseRef = BaseRef::Path(BasePath::Api(ApiBase::AdminCli));
const SERVICES: BaseRef = BaseRef::Path(BasePath::Api(ApiBase::AdminServices));

fn without_oauth() -> Admitted {
    let mut disabled: Vec<String> = vec!["oauth".to_owned()];
    loop {
        let ids: Vec<&str> = disabled.iter().map(String::as_str).collect();
        match reference().build(&profile(&ids)) {
            Ok(admitted) => return admitted,
            Err(CompositionError::BearerRoutesWithoutOauth { members }) => {
                let fresh: Vec<String> = members
                    .iter()
                    .map(|member| member.as_str().to_owned())
                    .filter(|member| !disabled.contains(member))
                    .collect();
                assert!(
                    !fresh.is_empty(),
                    "the refusal names a new member: {members:?}"
                );
                assert!(
                    !fresh.iter().any(|member| member == "scheduler"),
                    "the scheduler's admin sets are withheld, not refused: {members:?}"
                );
                disabled.extend(fresh);
            },
            Err(
                CompositionError::DisabledDependency { owner, .. }
                | CompositionError::WithheldDependency { owner, .. },
            ) if !disabled.iter().any(|held| held == owner.as_str()) => {
                disabled.push(owner.as_str().to_owned());
            },
            Err(error) => panic!("a composition without oauth boots: {error:?}"),
        }
    }
}

#[test]
fn without_oauth_the_scheduler_is_admitted_without_its_admin_sets() {
    let admitted = without_oauth();
    assert!(
        admitted
            .built()
            .members()
            .any(|member| member.owner.as_str() == "scheduler"),
        "the required scheduler boots without oauth"
    );
    assert!(
        admitted
            .routes()
            .iter()
            .all(|set| set.set.base() != CLI && set.set.base() != SERVICES),
        "no admin CLI or services set is admitted without oauth"
    );
    assert!(
        admitted.routes().iter().all(|set| set
            .set
            .defs()
            .iter()
            .all(|def| def.spec.policy != AuthzPolicy::admin())),
        "nothing admin-only is admitted without oauth"
    );
}

#[test]
fn with_oauth_the_admin_sets_are_admitted_admin_only_under_the_oauth_condition() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    for base in [CLI, SERVICES] {
        let set = admitted
            .routes()
            .iter()
            .find(|set| set.set.base() == base)
            .unwrap_or_else(|| panic!("the set at {base:?} is admitted"));
        assert_eq!(set.owner.as_str(), "scheduler");
        assert_eq!(set.set.conditions(), &[RouteCondition::TokenRevocations]);
        assert!(
            set.set
                .defs()
                .iter()
                .all(|def| def.spec.policy == AuthzPolicy::admin()),
            "{base:?}"
        );
    }
}
