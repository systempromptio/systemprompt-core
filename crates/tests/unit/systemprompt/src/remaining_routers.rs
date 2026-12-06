//! The member route sets that replaced the server's last hand mounts.
//!
//! `agent-http` serves the agent proxy and its registry from two
//! unconditional sets of one member, so whenever the proxy is admitted the
//! registry is too, and a registry request never falls through to the proxy's
//! `/{service_name}` route; without `agent-http` neither is admitted. The
//! scheduler, which serves the admin CLI and services routes, is required: a
//! profile that disables it is refused.

use systemprompt::{CompositionError, reference};
use systemprompt_extension::Admitted;
use systemprompt_extension::router::{ApiBase, BasePath, BaseRef};

use crate::probe::profile;

const AGENT_HTTP: &str = "agent-http";

fn admitted_without(disabled: &[&str]) -> Admitted {
    let mut disabled: Vec<String> = disabled.iter().map(|id| (*id).to_owned()).collect();
    loop {
        let ids: Vec<&str> = disabled.iter().map(String::as_str).collect();
        match reference().build(&profile(&ids)) {
            Ok(admitted) => return admitted,
            Err(
                CompositionError::DisabledDependency { owner, .. }
                | CompositionError::WithheldDependency { owner, .. },
            ) if !disabled.iter().any(|held| held == owner.as_str()) => {
                disabled.push(owner.as_str().to_owned());
            },
            Err(error) => panic!("the reference composition admits without {disabled:?}: {error}"),
        }
    }
}

fn agent_http_sets_at(admitted: &Admitted, base: ApiBase) -> usize {
    admitted
        .routes()
        .iter()
        .filter(|set| {
            set.owner.as_str() == AGENT_HTTP && set.set.base() == BaseRef::Path(BasePath::Api(base))
        })
        .inspect(|set| {
            assert!(
                set.set.conditions().is_empty(),
                "the {base:?} set of agent-http is unconditional"
            );
        })
        .count()
}

#[test]
fn the_agent_registry_is_admitted_whenever_the_agent_proxy_is() {
    let admitted = admitted_without(&[]);
    assert!(
        agent_http_sets_at(&admitted, ApiBase::Agents) >= 1,
        "agent-http serves the proxy at /api/v1/agents"
    );
    assert_eq!(
        agent_http_sets_at(&admitted, ApiBase::AgentsRegistry),
        1,
        "agent-http serves the registry beside its proxy"
    );

    let without = admitted_without(&[AGENT_HTTP]);
    assert!(
        !without.routes().iter().any(|set| matches!(
            set.set.base(),
            BaseRef::Path(BasePath::Api(ApiBase::Agents | ApiBase::AgentsRegistry))
        )),
        "without agent-http nothing is mounted under /api/v1/agents"
    );
}

#[test]
fn a_profile_cannot_disable_the_scheduler() {
    match reference().build(&profile(&["scheduler"])) {
        Err(CompositionError::RequiredDisabled(id)) => assert_eq!(id.as_str(), "scheduler"),
        Err(error) => panic!("disabling the scheduler is refused as required: {error}"),
        Ok(_) => panic!("a profile that disables the scheduler is refused"),
    }
}

#[test]
fn the_scheduler_serves_the_admin_cli_and_services_bases() {
    let admitted = admitted_without(&[]);
    for base in [ApiBase::AdminCli, ApiBase::AdminServices] {
        assert!(
            admitted
                .routes()
                .iter()
                .any(|set| set.owner.as_str() == "scheduler"
                    && set.set.base() == BaseRef::Path(BasePath::Api(base))),
            "the scheduler serves {base:?}"
        );
    }
}
