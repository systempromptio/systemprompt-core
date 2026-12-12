use std::str::FromStr;

use systemprompt_identifiers::UserId;
use systemprompt_models::auth::{AuthenticatedUser, Permission, UserType};
use systemprompt_models::mcp::Deployment;
use systemprompt_models::mcp::toolset::ToolAccess;

fn user(perms: Vec<Permission>) -> AuthenticatedUser {
    AuthenticatedUser::new(
        UserId::generate(),
        "alice".to_owned(),
        "alice@example.com".to_owned(),
        perms,
    )
}

fn scoped(scopes: Vec<Permission>) -> ToolAccess {
    ToolAccess {
        scopes,
        ..ToolAccess::default()
    }
}

#[test]
fn the_admin_member_scope_has_one_wire_string() {
    assert_eq!(Permission::AdminMember.as_str(), "admin:member");
    assert_eq!(
        Permission::from_str("admin:member").expect("parses"),
        Permission::AdminMember
    );
    assert_eq!(
        serde_json::to_string(&Permission::AdminMember).expect("serialises"),
        "\"admin:member\""
    );
    assert!(Permission::ALL_VARIANTS.contains(&"admin:member"));
    assert_eq!(Permission::AdminMember.as_user_type(), UserType::User);
}

#[test]
fn admin_satisfies_admin_member_and_admin_member_never_satisfies_admin() {
    assert!(Permission::Admin.grants(&Permission::AdminMember));
    assert!(Permission::AdminMember.grants(&Permission::AdminMember));
    assert!(!Permission::AdminMember.grants(&Permission::Admin));
    assert!(!Permission::User.grants(&Permission::AdminMember));
    assert!(!Permission::AdminMember.grants(&Permission::User));
    assert!(
        Permission::AdminMember.hierarchy_level() < Permission::Admin.hierarchy_level()
            && Permission::AdminMember.hierarchy_level() > Permission::User.hierarchy_level()
    );
}

#[test]
fn a_token_holding_admin_member_is_a_user_not_an_admin() {
    let holder = user(vec![Permission::AdminMember, Permission::User]);
    assert!(!holder.is_admin());
    assert_eq!(holder.user_type(), UserType::User);
}

#[test]
fn a_tool_in_the_admin_member_class_admits_the_scope_and_admin() {
    let class = scoped(vec![Permission::AdminMember]);
    assert!(class.permits(
        Some(&user(vec![Permission::AdminMember, Permission::User])),
        &[]
    ));
    assert!(class.permits(Some(&user(vec![Permission::Admin, Permission::User])), &[]));
    assert!(!class.permits(Some(&user(vec![Permission::User])), &[]));
}

#[test]
fn an_admin_tool_outside_the_class_refuses_the_scope() {
    let admin_only = scoped(vec![Permission::Admin]);
    assert!(!admin_only.permits(
        Some(&user(vec![Permission::AdminMember, Permission::User])),
        &[]
    ));
    assert!(admin_only.permits(Some(&user(vec![Permission::Admin, Permission::User])), &[]));
}

fn server(body: &str) -> Deployment {
    serde_yaml::from_str(&format!(
        "server_type: external\nendpoint: https://mcp.example.com/mcp\nenabled: true\n\
         display_in_web: false\n{body}"
    ))
    .expect("parses")
}

const USER_OAUTH: &str =
    "oauth:\n  required: true\n  scopes: [user]\n  audience: mcp\n  client_id: null\n";

#[test]
fn a_server_names_its_admin_member_tools_under_tools() {
    let d = server(&format!(
        "{USER_OAUTH}tools:\n  crm_list:\n    access:\n      scopes: [admin:member]\n  \
         crm_delete:\n    access:\n      scopes: [admin]\n"
    ));
    d.validate("crm").expect("a tool may declare admin:member");
    assert!(d.admits_admin_member("crm_list"));
    assert!(!d.admits_admin_member("crm_delete"));
    assert!(!d.admits_admin_member("crm_unlisted"));
}

#[test]
fn a_server_whose_oauth_scopes_list_admin_member_is_refused_at_load() {
    let d = server(
        "oauth:\n  required: true\n  scopes: [user, admin:member]\n  audience: mcp\n  client_id: null\n",
    );
    let msg = d
        .validate("crm")
        .expect_err("names single tools")
        .to_string();
    assert!(msg.contains("admin:member"), "{msg}");
}

#[test]
fn a_toolset_listing_admin_member_is_refused_at_load() {
    let d = server(&format!(
        "{USER_OAUTH}toolsets:\n  - id: crm\n    access:\n      scopes: [admin:member]\n"
    ));
    let msg = d
        .validate("crm")
        .expect_err("names single tools")
        .to_string();
    assert!(msg.contains("toolset 'crm'"), "{msg}");
}

#[test]
fn an_unknown_scope_in_a_tool_access_fails_to_parse() {
    let parsed: Result<Deployment, _> = serde_yaml::from_str(&format!(
        "server_type: external\nendpoint: https://mcp.example.com/mcp\nenabled: true\n\
         display_in_web: false\n{USER_OAUTH}tools:\n  crm_list:\n    access:\n      \
         scopes: [member_admin]\n"
    ));
    assert!(parsed.is_err());
}
