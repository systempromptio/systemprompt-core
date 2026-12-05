//! A schedule names only an agent its owner may run: the agent's user-role
//! scopes are held to the owner's roles, and its service scopes are not.

use systemprompt_agent_runs::schedules::may_run;
use systemprompt_traits::{AgentInfo, ServiceOAuthConfig};

fn agent(required: bool, scopes: &[&str]) -> AgentInfo {
    AgentInfo {
        name: "triage".to_owned(),
        port: 9001,
        enabled: true,
        oauth: ServiceOAuthConfig {
            required,
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            audience: "a2a".to_owned(),
            ema: false,
        },
    }
}

fn roles(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn an_admin_scoped_agent_is_refused_to_a_plain_user() {
    let admin_agent = agent(true, &["admin"]);
    assert!(!may_run(&admin_agent, &roles(&["user"])));
    assert!(!may_run(&admin_agent, &[]));
    assert!(may_run(&admin_agent, &roles(&["user", "admin"])));
}

#[test]
fn a_user_scoped_agent_is_open_to_any_person() {
    let user_agent = agent(true, &["user"]);
    assert!(may_run(&user_agent, &roles(&["user"])));
    assert!(may_run(&user_agent, &[]));
}

#[test]
fn service_scopes_and_an_open_agent_gate_no_one() {
    assert!(may_run(&agent(true, &["a2a", "mcp"]), &roles(&["user"])));
    assert!(may_run(&agent(false, &["admin"]), &roles(&["user"])));
}

#[test]
fn a_custom_scope_is_met_by_a_role_of_that_name() {
    let team_agent = agent(true, &["finance"]);
    assert!(!may_run(&team_agent, &roles(&["user"])));
    assert!(may_run(&team_agent, &roles(&["user", "finance"])));
    assert!(may_run(&team_agent, &roles(&["admin"])));
}
