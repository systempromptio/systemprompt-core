use systemprompt_models::auth::{BaseRoles, Permission};

#[test]
fn admin_role_grants_admin_and_user() {
    assert_eq!(
        BaseRoles::permissions_for(&["user".to_owned(), "admin".to_owned()]),
        vec![Permission::Admin, Permission::User]
    );
}

#[test]
fn other_roles_grant_user_only() {
    assert_eq!(
        BaseRoles::permissions_for(&["editor".to_owned()]),
        vec![Permission::User]
    );
    assert_eq!(BaseRoles::permissions_for(&[]), vec![Permission::User]);
}
