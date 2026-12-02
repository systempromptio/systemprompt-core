//! The runner's pure mappings: config from the instance URLs, the run
//! directory under the data root, the claimed request to its credentials
//! (named and purposed by the origin's declaration), the `a2a` origin's
//! declaration, and the admitted origin set: duplicates refused, undeclared
//! origins never admitted.

use std::path::Path;
use std::time::Duration;

use systemprompt_agent_runs::runner::{
    A2A_CREDENTIAL_NAME, A2A_RUNNER_MAX_CONCURRENT, AGENT_RUN_ORIGIN_KIND, AgentRunnerConfig,
    CREDENTIAL_GRACE, a2a_origin, credential_request,
};
use systemprompt_agent_runs::{RunOriginDecl, RunOrigins};
use systemprompt_extension::SlotError;
use systemprompt_identifiers::{AgentRunId, ExtensionId, PluginId, UserId};

use crate::repository::request;

#[test]
fn config_derives_gateway_and_hooks_from_the_internal_url() {
    let config = AgentRunnerConfig::new("http://127.0.0.1:8080/", "iss", Path::new("/data"));
    assert_eq!(config.gateway_base_url, "http://127.0.0.1:8080");
    assert_eq!(
        config.hooks.govern_url,
        "http://127.0.0.1:8080/api/public/hooks/govern"
    );
    assert_eq!(
        config.hooks.track_url,
        "http://127.0.0.1:8080/api/public/hooks/track"
    );
    assert_eq!(config.issuer, "iss");
    let id = AgentRunId::new("run-1");
    assert_eq!(config.layout(&id).root, Path::new("/data/agent-runs/run-1"));
}

#[test]
fn credentials_follow_the_row_user_and_request_plugin() {
    let mut req = request();
    req.plugin_id = Some(PluginId::new("gov-plugin"));
    req.max_budget_usd = Some(1.5);
    req.wall_clock = Duration::from_secs(60);
    let user = UserId::new("u-1");
    let id = AgentRunId::new("run-9");
    let issue = credential_request(&a2a_origin(), &user, &id, &req);
    assert_eq!(issue.user_id, user);
    assert_eq!(issue.name, "a2a-run-run-9");
    assert!(issue.scopes.is_empty());
    assert_eq!(issue.plugin_id, Some(PluginId::new("gov-plugin")));
    assert_eq!(issue.ttl, Duration::from_secs(60) + CREDENTIAL_GRACE);
    assert_eq!(issue.limits.max_budget_usd, Some(1.5));
    assert_eq!(issue.limits.max_requests, None);
    assert_eq!(issue.purpose, None, "a2a runs carry no purpose");
}

#[test]
fn a_declared_origin_names_and_purposes_its_credentials() {
    let decl = RunOriginDecl::new("blog_farm")
        .credential_name("blog-farm")
        .purpose("farm");
    let id = AgentRunId::new("run-7");
    let issue = credential_request(&decl, &UserId::new("u-2"), &id, &request());
    assert_eq!(issue.name, "blog-farm-run-7");
    assert_eq!(issue.purpose.as_deref(), Some("farm:run-7"));

    let defaulted = RunOriginDecl::new("nightly");
    assert_eq!(defaulted.credential_name_for(&id), "nightly-run-run-7");
    assert_eq!(defaulted.purpose_for(&id), None);
}

#[test]
fn a2a_is_declared_with_its_token_name_and_bounded_concurrency() {
    assert_eq!(AGENT_RUN_ORIGIN_KIND, "a2a");
    assert_eq!(A2A_RUNNER_MAX_CONCURRENT, 2);
    let decl = a2a_origin();
    assert_eq!(decl.name, AGENT_RUN_ORIGIN_KIND);
    assert_eq!(decl.max_concurrent, 2);
    assert_eq!(decl.credential_name, A2A_CREDENTIAL_NAME);
    assert_eq!(decl.purpose, None);
}

#[test]
fn two_origins_with_one_name_are_refused() {
    let error = RunOrigins::declared(
        &ExtensionId::new("probe"),
        [RunOriginDecl::new("twice"), RunOriginDecl::new("twice")],
    )
    .expect_err("a duplicate name refuses");
    assert!(
        matches!(&error, SlotError::DuplicateId { slot: "agent_run_origins", id } if id == "twice"),
        "{error:?}"
    );
}

#[test]
fn an_origin_with_no_concurrency_is_refused() {
    let error = RunOrigins::declared(
        &ExtensionId::new("probe"),
        [RunOriginDecl::new("idle").max_concurrent(0)],
    )
    .expect_err("zero concurrency refuses");
    assert!(
        matches!(
            error,
            SlotError::Refused {
                slot: "agent_run_origins",
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn only_a_declared_origin_is_admitted() {
    let owner = ExtensionId::new("probe");
    let origins = RunOrigins::declared(
        &owner,
        [RunOriginDecl::new("beta"), RunOriginDecl::new("alpha")],
    )
    .expect("two origins declare");
    assert_eq!(origins.names(), ["alpha", "beta"]);
    assert!(origins.contains("alpha"));
    assert_eq!(origins.owner_of("beta"), Some(&owner));
    assert_eq!(
        origins
            .admit("alpha")
            .map(|origin| origin.as_str().to_owned()),
        Some("alpha".to_owned())
    );
    assert!(!origins.contains("ghost"));
    assert!(
        origins.admit("ghost").is_none(),
        "an undeclared origin is never admitted"
    );
    assert_eq!(origins.owner_of("ghost"), None);
}
