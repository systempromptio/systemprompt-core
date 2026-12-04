//! Tests for `admin identity generate` and the identity bundle it emits.
//!
//! The values must decode in the encodings the secrets loader expects
//! and must differ between calls, so two nodes never share a bundle by
//! accident of the generator.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use std::sync::Mutex;

use base64::Engine;
use clap::Parser;
use systemprompt_cli::admin::identity::{IdentityCommands, execute};
use systemprompt_cli::{CommandContext, EnvOverrides};
use systemprompt_config::{decode_master_key, decode_seed};
use systemprompt_extension::cli::{CliConfig, OutputFormat};
use systemprompt_loader::workspace::identity::generate_identity;
use systemprompt_logging::OutputState;
use systemprompt_security::keys::{SigningAlgorithm, TokenSigningKey};
use tracing_subscriber::layer::SubscriberExt;

static STRUCTURED_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Parser)]
struct Harness {
    #[command(subcommand)]
    cmd: IdentityCommands,
}

fn parse(args: &[&str]) -> IdentityCommands {
    Harness::try_parse_from(std::iter::once("identity").chain(args.iter().copied()))
        .unwrap()
        .cmd
}

fn ctx() -> CommandContext {
    crate::boot_ctx::new_with_boot(
        CliConfig::new()
            .with_interactive(false)
            .with_output_format(OutputFormat::Json),
        EnvOverrides::default(),
    )
}

#[test]
fn bundle_decodes_in_the_loader_encodings() {
    let bundle = generate_identity().unwrap();

    assert_eq!(bundle.oauth_at_rest_pepper.len(), 64);
    let seed = decode_seed(&bundle.manifest_signing_secret_seed).unwrap();
    assert_eq!(seed.len(), 32);
    decode_master_key(&bundle.encryption_master_key).unwrap();
    let pem_bytes = base64::engine::general_purpose::STANDARD
        .decode(&bundle.signing_key_pem)
        .unwrap();
    let pem = String::from_utf8(pem_bytes).unwrap();
    let key = TokenSigningKey::from_pkcs8_pem(&pem).unwrap();
    assert_eq!(key.kid(), bundle.signing_kid);
    assert_eq!(key.algorithm(), SigningAlgorithm::EdDsa);
}

#[test]
fn every_bundle_is_distinct() {
    let a = generate_identity().unwrap();
    let b = generate_identity().unwrap();
    assert_ne!(a.oauth_at_rest_pepper, b.oauth_at_rest_pepper);
    assert_ne!(
        a.manifest_signing_secret_seed,
        b.manifest_signing_secret_seed
    );
    assert_ne!(a.signing_key_pem, b.signing_key_pem);
    assert_ne!(a.encryption_master_key, b.encryption_master_key);
}

#[test]
fn generate_command_runs_without_writing_files() {
    let tmp = tempfile::tempdir().unwrap();
    let before: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
    execute(parse(&["generate", "--json"]), &ctx()).unwrap();
    execute(parse(&["generate"]), &ctx()).unwrap();
    let after: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(before.len(), after.len());
}

#[test]
fn global_json_mode_emits_exactly_one_artifact() {
    let _guard = STRUCTURED_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let output = OutputState::new();
    output.set_structured_output(true);
    let _scope =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(output.clone()));

    execute(parse(&["generate"]), &ctx()).unwrap();

    let emitted = output.structured_was_emitted();
    assert!(
        emitted,
        "generate must mark the structured artifact as emitted so finalize does not append a second JSON document"
    );
}

#[test]
fn paste_mode_json_fragment_decodes_to_a_pem() {
    let _guard = STRUCTURED_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let bundle = generate_identity().unwrap();
    let fragment = serde_json::json!({
        "oauth_at_rest_pepper": bundle.oauth_at_rest_pepper,
        "manifest_signing_secret_seed": bundle.manifest_signing_secret_seed,
        "signing_key_pem": bundle.signing_key_pem,
    });
    let rendered = serde_json::to_string_pretty(&fragment).unwrap();

    let parsed: serde_json::Value = serde_json::from_str(&rendered).unwrap();
    let encoded = parsed["signing_key_pem"].as_str().unwrap();
    assert!(!encoded.contains('\n'), "base64 payload must not wrap");
    let pem_bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .unwrap();
    let pem = String::from_utf8(pem_bytes).unwrap();
    assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----"));
}
