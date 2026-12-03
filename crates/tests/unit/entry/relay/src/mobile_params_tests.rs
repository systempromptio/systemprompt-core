use systemprompt_relay::credential::{
    AuthorizationCode, ConsentRequest, CredentialHash, MobileCredential,
};
use systemprompt_relay::ids::RelayDeviceId;
use systemprompt_relay_entry::accounts::MobileAccount;
use systemprompt_relay_entry::auth::verify_desktop;
use systemprompt_relay_entry::mobile::branding::Branding;
use systemprompt_relay_entry::mobile::page::escape;
use systemprompt_relay_entry::mobile::params::{
    AuthorizeParamError, AuthorizeQuery, callback, challenge_of, valid_verifier, validate,
};
use systemprompt_relay_entry::mobile::{REDIRECT_URI, jwt};

use crate::support::{authority, user};

const RFC_VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const RFC_CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

fn query() -> AuthorizeQuery {
    AuthorizeQuery {
        redirect_uri: Some(REDIRECT_URI.to_owned()),
        code_challenge: Some(RFC_CHALLENGE.to_owned()),
        code_challenge_method: Some("S256".to_owned()),
        state: Some("a".repeat(43)),
        device_name: Some("  Pixel 9  ".to_owned()),
    }
}

#[test]
fn s256_matches_the_rfc_7636_vector_and_verifiers_are_bounded() {
    assert_eq!(challenge_of(RFC_VERIFIER), RFC_CHALLENGE);
    assert!(valid_verifier(RFC_VERIFIER));
    assert!(valid_verifier(&"~".repeat(128)));
    assert!(!valid_verifier(&"a".repeat(42)));
    assert!(!valid_verifier(&"a".repeat(129)));
    assert!(!valid_verifier(&format!("{}+", "a".repeat(43))));
}

#[test]
fn a_well_formed_authorize_request_is_accepted_and_trimmed() {
    let request = validate(query()).expect("valid");
    assert_eq!(request.challenge, RFC_CHALLENGE);
    assert_eq!(request.device_name, "Pixel 9");
    let defaulted = validate(AuthorizeQuery {
        code_challenge_method: None,
        device_name: None,
        ..query()
    })
    .expect("valid");
    assert_eq!(defaulted.device_name, "Phone");
}

#[test]
fn every_malformed_parameter_is_refused() {
    let cases = [
        (
            AuthorizeQuery {
                redirect_uri: None,
                ..query()
            },
            AuthorizeParamError::RedirectUri,
        ),
        (
            AuthorizeQuery {
                redirect_uri: Some(format!("{REDIRECT_URI}/")),
                ..query()
            },
            AuthorizeParamError::RedirectUri,
        ),
        (
            AuthorizeQuery {
                redirect_uri: Some("http://127.0.0.1:1/cb".to_owned()),
                ..query()
            },
            AuthorizeParamError::RedirectUri,
        ),
        (
            AuthorizeQuery {
                code_challenge_method: Some("plain".to_owned()),
                ..query()
            },
            AuthorizeParamError::Method,
        ),
        (
            AuthorizeQuery {
                code_challenge: Some("short".to_owned()),
                ..query()
            },
            AuthorizeParamError::Challenge,
        ),
        (
            AuthorizeQuery {
                state: Some("a".repeat(31)),
                ..query()
            },
            AuthorizeParamError::State,
        ),
        (
            AuthorizeQuery {
                state: Some(format!("{} ", "a".repeat(40))),
                ..query()
            },
            AuthorizeParamError::State,
        ),
        (
            AuthorizeQuery {
                device_name: Some("x".repeat(65)),
                ..query()
            },
            AuthorizeParamError::DeviceName,
        ),
    ];
    for (query, error) in cases {
        assert_eq!(validate(query), Err(error));
    }
}

#[test]
fn the_callback_is_the_constant_uri_with_escaped_values() {
    assert_eq!(
        callback(&[("code", "spra1_x"), ("state", "a b&c")]),
        format!("{REDIRECT_URI}?code=spra1_x&state=a%20b%26c")
    );
}

#[test]
fn the_page_escapes_and_the_branding_drops_unsafe_values() {
    assert_eq!(
        escape(r#"<a href="x">'&"#),
        "&lt;a href=&quot;x&quot;&gt;&#39;&amp;"
    );
    let branding = Branding::from_theme_yaml(
        "branding:\n  display_name: ' Acme '\n  theme_color: 'red;}'\n  logo_light: '//evil/x.png'\n",
    );
    assert_eq!(branding.display_name, "Acme");
    assert_eq!(branding.theme_color, Branding::default().theme_color);
    assert_eq!(branding.logo, None);
    assert_eq!(Branding::from_theme_yaml("not: [yaml"), Branding::default());
}

#[test]
fn the_secrets_have_distinct_prefixes_and_hash_only_their_own_kind() {
    let (code, code_hash) = AuthorizationCode::mint();
    let (request, _) = ConsentRequest::mint();
    let (mobile, _) = MobileCredential::mint();
    assert_eq!(CredentialHash::of_code(code.expose()), Some(code_hash));
    assert_eq!(CredentialHash::of_code(request.expose()), None);
    assert_eq!(CredentialHash::of_consent_request(mobile.expose()), None);
    assert_eq!(CredentialHash::of_presented(mobile.expose()), None);
}

#[test]
fn the_phone_token_is_bound_to_its_device_and_is_not_a_desktop() {
    let account = MobileAccount {
        user: user("alice"),
        name: "alice".to_owned(),
        email: "alice@example.test".to_owned(),
        roles: vec!["user".to_owned()],
    };
    let device = RelayDeviceId::generate();
    let token = jwt::mint(authority().as_ref(), &account, device).expect("issue");
    assert_eq!(token.expires_in, 3_600);
    let identity = jwt::verify(authority().as_ref(), &token.token).expect("a phone token");
    assert_eq!(identity.device, device);
    assert_eq!(identity.user, user("alice"));
    assert!(verify_desktop(authority().as_ref(), &token.token).is_err());
}
