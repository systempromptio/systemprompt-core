//! Credential rules, references, grants and redaction, ported from the desktop
//! app's farm credential tests.

use systemprompt_routines::credentials::{
    CredentialField, CredentialGrant, CredentialName, CredentialProblem, CredentialUse, REDACTED,
    SecretValue, credential_problems, credential_refs, grants_of, lookup_of, redact_run,
    redact_text,
};
use systemprompt_routines::model::{RoutineCredential, RoutineCredentialKind, RoutineRun};

use crate::fixtures::{DEFINITION, RUN, TestResult, definition};

fn problems(
    kind: RoutineCredentialKind,
    name: &str,
    value: &str,
) -> Vec<(CredentialField, CredentialProblem)> {
    credential_problems(kind, name, &SecretValue::new(value.to_owned()))
        .into_iter()
        .collect()
}

#[test]
fn the_rules_name_the_field_that_breaks_them() {
    use CredentialField::{Name, Value};
    use RoutineCredentialKind::{Generic, GitToken, McpToken, McpUrl};
    assert_eq!(problems(GitToken, "github", "ghp_x").len(), 0);
    assert_eq!(
        problems(GitToken, "", "x"),
        [(Name, CredentialProblem::NameEmpty)]
    );
    assert_eq!(
        problems(GitToken, &"a".repeat(64), "x"),
        [(Name, CredentialProblem::NameLong)]
    );
    assert_eq!(
        problems(GitToken, "-a", "x"),
        [(Name, CredentialProblem::NameStart)]
    );
    assert_eq!(
        problems(GitToken, "a b", "x"),
        [(Name, CredentialProblem::NameLetters)]
    );
    assert_eq!(
        problems(GitToken, "a", ""),
        [(Value, CredentialProblem::ValueEmpty)]
    );
    assert_eq!(
        problems(GitToken, "a", &"x".repeat(4097)),
        [(Value, CredentialProblem::ValueLong)]
    );
    assert_eq!(
        problems(McpToken, "a", "to ken"),
        [(Value, CredentialProblem::TokenSpaces)]
    );
    assert_eq!(
        problems(McpUrl, "a", "http://x"),
        [(Value, CredentialProblem::AddressShape)]
    );
    assert_eq!(problems(McpUrl, "a", "https://mcp.example/key").len(), 0);
    assert_eq!(
        problems(Generic, "a", "short"),
        [(Value, CredentialProblem::ValueShort)]
    );
    assert_eq!(lookup_of(Generic), "credentials:generic,git_token");
}

#[test]
fn a_secret_never_prints_and_is_redacted_from_runs() -> TestResult {
    let secret = SecretValue::new("ghp_supersecret".to_owned());
    assert_eq!(format!("{secret:?}"), REDACTED);
    assert_eq!(
        redact_text("token ghp_supersecret used", std::slice::from_ref(&secret)),
        format!("token {REDACTED} used")
    );
    let mut run: RoutineRun = serde_json::from_str(RUN)?;
    run.summary = Some("cloned with ghp_supersecret".to_owned());
    redact_run(&mut run, &[secret]);
    assert_eq!(run.summary.as_deref(), Some("cloned with [redacted]"));
    assert!(!serde_json::to_string(&run)?.contains("ghp_supersecret"));
    Ok(())
}

#[test]
fn a_routine_names_its_credentials_and_each_has_a_grant() -> TestResult {
    let mut routine = definition(DEFINITION)?;
    routine
        .options
        .insert("access".to_owned(), serde_json::json!("github"));
    routine.options.insert(
        "envCredentials".to_owned(),
        serde_json::json!({ "API_KEY": "api", "SP": "sp-gateway" }),
    );
    let refs = credential_refs(&routine);
    let uses: Vec<&CredentialUse> = refs.iter().map(|reference| &reference.usage).collect();
    assert_eq!(uses.len(), 4);
    assert_eq!(uses[0], &CredentialUse::Repository);
    let saved = [
        RoutineCredential {
            name: "github".to_owned(),
            kind: "git_token".to_owned(),
            cloud: false,
        },
        RoutineCredential {
            name: "linear-token".to_owned(),
            kind: "mcp_url".to_owned(),
            cloud: false,
        },
        RoutineCredential {
            name: "sp-gateway".to_owned(),
            kind: "gateway_pat".to_owned(),
            cloud: true,
        },
    ];
    assert_eq!(
        grants_of(&refs, &saved),
        [
            CredentialGrant::Granted,
            CredentialGrant::OtherKind,
            CredentialGrant::Missing,
            CredentialGrant::Managed,
        ]
    );
    assert!(CredentialName::try_new("sp-gateway").is_ok_and(|name| name.is_managed()));
    assert!(CredentialName::try_new("bad name").is_err());
    Ok(())
}
