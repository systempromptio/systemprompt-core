//! One rule decides whether held permissions may use an agent that declares
//! required scopes, for the proxy and for a schedule's owner alike: an
//! agent that requires OAuth but declares no scope admits no one, a service
//! scope must be held as a permission, and `admin` satisfies every scope.

use systemprompt_models::auth::{BaseRoles, Permission};

fn scopes(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

fn held(roles: &[&str]) -> Vec<Permission> {
    BaseRoles::permissions_for(&scopes(roles))
}

#[test]
fn an_admin_scoped_agent_is_refused_to_a_plain_user() {
    let required = scopes(&["admin"]);
    assert!(!Permission::admits(&required, true, &held(&["user"])));
    assert!(!Permission::admits(&required, true, &[]));
    assert!(Permission::admits(
        &required,
        true,
        &held(&["user", "admin"])
    ));
}

#[test]
fn a_user_scoped_agent_is_open_to_every_person_and_closed_to_no_permission() {
    let required = scopes(&["user"]);
    assert!(Permission::admits(&required, true, &held(&["user"])));
    assert!(Permission::admits(&required, true, &held(&[])));
    assert!(!Permission::admits(&required, true, &[]));
}

#[test]
fn an_agent_requiring_oauth_with_no_scopes_admits_no_one() {
    assert!(!Permission::admits(&[], true, &held(&["user"])));
    assert!(!Permission::admits(&[], true, &held(&["admin"])));
}

#[test]
fn a_service_scope_is_a_gate_a_person_does_not_hold() {
    let required = scopes(&["a2a", "mcp"]);
    assert!(!Permission::admits(&required, true, &held(&["user"])));
    assert!(Permission::admits(&required, true, &[Permission::A2a]));
    assert!(Permission::admits(&required, true, &held(&["admin"])));
}

#[test]
fn an_agent_that_does_not_require_oauth_admits_anyone() {
    assert!(Permission::admits(&scopes(&["admin"]), false, &[]));
}

#[test]
fn a_custom_scope_is_met_only_by_a_permission_of_that_name() {
    let required = scopes(&["finance"]);
    assert!(!Permission::admits(
        &required,
        true,
        &held(&["user", "finance"])
    ));
    assert!(!Permission::admits(&required, true, &held(&["admin"])));
}
