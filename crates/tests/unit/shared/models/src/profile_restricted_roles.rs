//! `security.restricted_roles` compiles into a list that is matched on one
//! reading of a path, and a declaration that confines nothing definite is
//! refused with a typed error. `security.anonymous_access` refuses anonymous
//! callers by default.

use systemprompt_manifest::SecurityConfig;
use systemprompt_manifest::profile::{
    AnonymousAccessConfig, PathTemplateFault, RestrictedRoleConfig, RestrictedRoleError,
    RestrictedRoles, RestrictedRouteConfig,
};

use crate::profile_validation::{errors_of, valid_profile};

const MINIMAL_SECURITY: &str = "jwt_access_token_expiration: 3600\njwt_refresh_token_expiration: \
                                86400\njwt_audiences: [api]\n";

fn route(methods: &[&str], path: &str) -> RestrictedRouteConfig {
    RestrictedRouteConfig {
        methods: methods.iter().map(|method| (*method).to_owned()).collect(),
        path: path.to_owned(),
    }
}

fn role(name: &str, routes: Vec<RestrictedRouteConfig>) -> RestrictedRoleConfig {
    RestrictedRoleConfig {
        role: name.to_owned(),
        routes,
    }
}

fn demo() -> RestrictedRoles {
    RestrictedRoles::compile(&[
        role(
            "demo",
            vec![
                route(&["GET"], "/api/v1/sessions"),
                route(&["GET", "PATCH"], "/api/v1/sessions/{context_id}"),
                route(&["GET"], "/api/v1/files/{*path}"),
            ],
        ),
        role("guest", vec![route(&["POST"], "/api/v1/guestbook")]),
    ])
    .expect("a well-formed declaration compiles")
}

fn held(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn admitted(method: &str, path: &str) -> bool {
    demo().admits(&held(&["user", "demo"]), method, path, None)
}

fn refusal(declared: &[RestrictedRoleConfig]) -> RestrictedRoleError {
    RestrictedRoles::compile(declared).expect_err("the declaration is refused")
}

#[test]
fn only_an_account_with_the_role_and_without_admin_is_confined() {
    let roles = demo();
    assert!(roles.confines(&held(&["demo"])));
    assert!(roles.confines(&held(&["user", "Demo"])));
    assert!(!roles.confines(&held(&["user"])));
    assert!(!roles.confines(&held(&[])));
    assert!(!roles.confines(&held(&["demo", "admin"])));
    assert!(!RestrictedRoles::default().confines(&held(&["demo"])));
}

#[test]
fn a_route_is_admitted_by_method_and_template() {
    assert!(admitted("GET", "/api/v1/sessions"));
    assert!(admitted("GET", "/api/v1/sessions/one"));
    assert!(admitted("PATCH", "/api/v1/sessions/one"));
    assert!(admitted("GET", "/api/v1/files/a/b/c"));
    for (method, path) in [
        ("POST", "/api/v1/sessions"),
        ("HEAD", "/api/v1/sessions"),
        ("CONNECT", "/api/v1/sessions"),
        ("DELETE", "/api/v1/sessions/one"),
        ("GET", "/api/v1/sessions/one/stream"),
        ("GET", "/api/v1/files"),
        ("GET", "/api/v1"),
        ("GET", "/"),
        ("POST", "/api/v1/guestbook"),
    ] {
        assert!(!admitted(method, path), "{method} {path}");
    }
}

#[test]
fn two_restricted_roles_reach_the_routes_of_both() {
    let both = held(&["demo", "guest"]);
    assert!(demo().admits(&both, "POST", "/api/v1/guestbook", None));
    assert!(demo().admits(&both, "GET", "/api/v1/sessions", None));
}

#[test]
fn a_path_with_more_than_one_reading_is_refused() {
    for path in [
        "/api/v1/sessions/",
        "//api/v1/sessions",
        "/api//v1/sessions",
        "/api/v1/sessions/..",
        "/api/v1/sessions/.",
        "/api/v1/sessions/%2e%2e",
        "/api/v1/sessions/%2E",
        "/api/v1/sessions/a%2Fb",
        "/api/v1/sessions/a%5cb",
        "/api/v1/sessions/a%252fb",
        "/api/v1/sessions/a;b",
        "/api/v1/sessions/a%00",
        "/api/v1/sessions/a%zz",
        "/api/v1/sessions/a%2",
        "/api/v1/sessions/%ff",
        "/api/v1/files/a/../b",
        "/api/v1/files//b",
        "api/v1/sessions",
        "",
    ] {
        assert!(!admitted("GET", path), "{path:?}");
    }
    assert!(admitted("GET", "/api/v1/sessions/a%20b"));
}

#[test]
fn a_parameter_does_not_admit_a_literal_route_beside_it() {
    let roles = held(&["demo"]);
    let matched = |route| demo().admits(&roles, "GET", "/api/v1/sessions/export", Some(route));
    assert!(matched("/api/v1/sessions/{context_id}"));
    assert!(matched("/api/v1/sessions/{id}"));
    assert!(matched("/api/v1/{*rest}"));
    assert!(!matched("/api/v1/sessions/export"));
}

#[test]
fn a_public_page_path_is_judged_with_or_without_its_trailing_slash() {
    for path in ["/", "/blog", "/blog/", "/css/site.css"] {
        assert!(RestrictedRoles::is_unambiguous(path), "{path}");
    }
    for path in ["//", "/blog//", "/a/../b", "/a%2fb", "blog"] {
        assert!(!RestrictedRoles::is_unambiguous(path), "{path}");
    }
}

#[test]
fn a_role_that_cannot_be_restricted_is_refused() {
    assert_eq!(
        refusal(&[role(" ", vec![])]),
        RestrictedRoleError::EmptyRole
    );
    assert_eq!(
        refusal(&[role("demo ", vec![])]),
        RestrictedRoleError::PaddedRole {
            role: "demo ".to_owned()
        }
    );
    for admin in ["admin", "Admin"] {
        assert_eq!(
            refusal(&[role(admin, vec![])]),
            RestrictedRoleError::AdminRole {
                role: admin.to_owned()
            }
        );
    }
    assert_eq!(
        refusal(&[role("demo", vec![]), role("DEMO", vec![])]),
        RestrictedRoleError::DuplicateRole {
            role: "DEMO".to_owned()
        }
    );
}

#[test]
fn a_route_with_no_method_or_an_unknown_one_is_refused() {
    assert!(matches!(
        refusal(&[role("demo", vec![route(&[], "/x")])]),
        RestrictedRoleError::NoMethods { .. }
    ));
    for method in ["get", "FETCH", "*"] {
        assert!(
            matches!(
                refusal(&[role("demo", vec![route(&["GET", method], "/x")])]),
                RestrictedRoleError::UnknownMethod { .. }
            ),
            "{method}"
        );
    }
}

#[test]
fn a_malformed_template_is_refused_with_its_fault() {
    for (path, expected) in [
        ("x", PathTemplateFault::NotAbsolute),
        ("", PathTemplateFault::NotAbsolute),
        ("/", PathTemplateFault::EmptySegment),
        ("/a/", PathTemplateFault::EmptySegment),
        ("/a//b", PathTemplateFault::EmptySegment),
        ("/{*rest}/b", PathTemplateFault::RestNotLast),
        ("/a{id}", PathTemplateFault::BadParameter),
        ("/{id", PathTemplateFault::BadParameter),
        ("/{}", PathTemplateFault::BadParameter),
        ("/{*}", PathTemplateFault::BadParameter),
        ("/..", PathTemplateFault::BadLiteral),
        ("/a*", PathTemplateFault::BadLiteral),
        ("/a?b=c", PathTemplateFault::BadLiteral),
        ("/a%2fb", PathTemplateFault::BadLiteral),
    ] {
        match refusal(&[role("demo", vec![route(&["GET"], path)])]) {
            RestrictedRoleError::MalformedTemplate { fault, .. } => {
                assert_eq!(fault, expected, "{path:?}");
            },
            other => panic!("{path:?}: {other}"),
        }
    }
}

#[test]
fn the_profile_reads_the_block_and_reports_a_refused_one() {
    let yaml = format!(
        "{MINIMAL_SECURITY}restricted_roles:\n  - role: demo\n    routes:\n      - {{ methods: \
         [GET], path: /api/v1/sessions }}\n"
    );
    let security: SecurityConfig = serde_yaml::from_str(&yaml).expect("the block parses");
    assert_eq!(
        security.restricted_roles,
        vec![role("demo", vec![route(&["GET"], "/api/v1/sessions")])]
    );

    let unknown = format!("{MINIMAL_SECURITY}restricted_roles:\n  - role: demo\n    paths: []\n");
    let error = serde_yaml::from_str::<SecurityConfig>(&unknown).expect_err("unknown field");
    assert!(error.to_string().contains("paths"), "{error}");

    let mut profile = valid_profile();
    profile.security.restricted_roles = vec![role("admin", vec![])];
    let errors = errors_of(&profile);
    assert!(errors.contains("security.restricted_roles"), "{errors}");
}

#[test]
fn the_defaults_restrict_no_role_and_refuse_anonymous_gateway_callers() {
    let security: SecurityConfig = serde_yaml::from_str(MINIMAL_SECURITY).expect("parses");
    assert!(security.restricted_roles.is_empty());
    assert_eq!(
        security.anonymous_access,
        AnonymousAccessConfig {
            gateway: false,
            model_catalog: true,
        }
    );
    let written = serde_yaml::to_string(&security).expect("serialises");
    assert!(!written.contains("restricted_roles"), "{written}");
    assert!(!written.contains("anonymous_access"), "{written}");
}
