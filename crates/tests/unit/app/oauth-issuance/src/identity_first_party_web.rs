use systemprompt_identifiers::ClientId;
use systemprompt_oauth_issuance::IdentityPlane;
use systemprompt_oauth_issuance::identity::declaration::{DeclaredClient, DeclaredClientKind};
use systemprompt_provider_contracts::ConfigPlane;

const CONSOLE_YAML: &str = r"
users:
  - email: ops@example.com
    name: Ops
    roles: [admin]
oauth_clients:
  - client_id: console
    name: Console
    owner: ops@example.com
    kind: first_party_web
    redirect_uris:
      - /admin/login
      - https://console.example.com/admin/login
    scopes: [admin, user]
";

fn console() -> DeclaredClient {
    DeclaredClient {
        client_id: ClientId::new("console"),
        name: "Console".to_owned(),
        owner: "ops@example.com".to_owned(),
        redirect_uris: vec![
            "/admin/login".to_owned(),
            "https://console.example.com/admin/login".to_owned(),
        ],
        grant_types: vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
        scopes: vec!["admin".to_owned(), "user".to_owned()],
        secret_key: None,
        active: true,
        person_ui: false,
        kind: DeclaredClientKind::FirstPartyWeb,
    }
}

#[test]
fn a_member_declares_its_web_ui_as_first_party_web_in_yaml() {
    let dir = tempfile::tempdir().expect("tempdir");
    let identity = dir.path().join("identity");
    std::fs::create_dir_all(&identity).expect("mkdir");
    std::fs::write(identity.join("console.yaml"), CONSOLE_YAML).expect("write");
    let declared = IdentityPlane
        .load_declared(dir.path())
        .expect("load")
        .expect("declared");
    let value = declared
        .entries
        .get("oauth_client:console")
        .expect("console entity");
    let value: serde_json::Value = serde_json::from_str(value).expect("json");
    assert_eq!(value["kind"], "first_party_web", "{value}");
    let rendered = IdentityPlane
        .render_declarations(&declared.entries)
        .expect("render");
    assert!(rendered.contains("first_party_web"), "{rendered}");
}

#[test]
fn a_standard_client_keeps_its_canonical_value() {
    let mut client = console();
    client.kind = DeclaredClientKind::Standard;
    let value = serde_json::to_string(&client.value()).expect("encode");
    assert!(!value.contains("kind"), "{value}");
    assert!(console().value().kind.is_first_party_web());
}

#[test]
fn a_first_party_web_client_is_public_and_code_only() {
    let mut secret = console();
    secret.secret_key = Some("console_secret".to_owned());
    assert!(secret.validate().is_err());
    let mut machine = console();
    machine.grant_types.push("client_credentials".to_owned());
    assert!(machine.validate().is_err());
    let mut refresh_only = console();
    refresh_only.grant_types = vec!["refresh_token".to_owned()];
    assert!(refresh_only.validate().is_err());
    let mut both = console();
    both.person_ui = true;
    assert!(both.validate().is_err());
}

#[test]
fn a_first_party_web_client_is_never_a_platform_client() {
    for id in [
        "sp_web",
        "sp_bridge",
        "sp_cli",
        "sys_agent",
        "https://x.example/c",
    ] {
        let mut client = console();
        client.client_id = ClientId::new(id);
        assert!(client.validate().is_err(), "{id}");
    }
}

#[test]
fn a_first_party_web_client_redirects_only_on_one_https_site() {
    for uris in [
        vec!["http://console.example.com/admin/login"],
        vec!["http://localhost:8080/admin/login"],
        vec!["//console.example.com/admin/login"],
        vec!["https://console.example.com/cb#frag"],
        vec!["com.example.desk:/oauth"],
        vec!["https://a.example.com/cb", "https://b.example.com/cb"],
        vec![],
    ] {
        let mut client = console();
        client.redirect_uris = uris.iter().map(|u| (*u).to_owned()).collect();
        assert!(client.validate().is_err(), "{uris:?}");
    }
    let mut path_only = console();
    path_only.redirect_uris = vec!["/admin/login".to_owned()];
    path_only
        .validate()
        .expect("a path on the site is same-site");
}
