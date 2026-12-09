use base64::Engine;
use systemprompt_bridge::gateway::manifest::{
    AgentEntry, AgentId, AgentName, ArtifactEntry, EnvelopeSignature, MANIFEST_SCHEMA_VERSION,
    ManagedMcpServer, ManifestSigAlg, PluginEntry, PluginFile, RuleEntry, SignedManifest,
    SignedManifestEnvelope, SkillEntry, TenantId, UserInfo, ValidatedUrl, key_id_for_pubkey,
    verify_envelope,
};
use systemprompt_bridge::gateway::manifest_version::ManifestVersion;
use systemprompt_bridge::ids::{ManifestSignature, Sha256Digest};
use systemprompt_identifiers::{
    LibraryArtifactId, MarketplaceRuleId, McpServerId, PluginId, RuleName, SkillId, SkillName,
};

const FAKE_SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FAKE_SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const FAKE_SHA_C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
use systemprompt_security::keys::SigningKeys;
use systemprompt_security::manifest_signing;
use systemprompt_test_fixtures::unique_user_id;

const SEED_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

fn sample_manifest() -> SignedManifest {
    let user_id = unique_user_id("manifest-signing");
    SignedManifest {
        min_schema_version: MANIFEST_SCHEMA_VERSION,
        min_bridge_version: None,
        manifest_version: ManifestVersion::try_new("2026-04-27T00:00:00Z-deadbeef")
            .expect("valid manifest version"),
        issued_at: chrono::DateTime::parse_from_rfc3339("2026-04-27T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        not_before: chrono::DateTime::parse_from_rfc3339("2026-04-27T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id: user_id.clone(),
        tenant_id: Some(TenantId::new("tenant_xyz")),
        user: Some(UserInfo {
            id: user_id,
            name: "alice".into(),
            email: "alice@example.com".into(),
            display_name: Some("Alice".into()),
            roles: vec!["admin".into(), "developer".into()],
        }),
        plugins: vec![PluginEntry {
            id: PluginId::try_new("plugin_one").unwrap(),
            version: "1.2.3".into(),
            sha256: Sha256Digest::try_new(FAKE_SHA_A).unwrap(),
            files: vec![PluginFile {
                path: "plugin.json".into(),
                sha256: Sha256Digest::try_new(FAKE_SHA_B).unwrap(),
                size: 42,
            }],
            hooks: Default::default(),
            publication: None,
        }],
        skills: vec![SkillEntry {
            publication: None,
            id: SkillId::try_new("skill_one").unwrap(),
            name: SkillName::try_new("Skill One").unwrap(),
            description: "first skill".into(),
            file_path: "/skills/one.md".into(),
            tags: vec!["a".into(), "b".into()],
            sha256: Sha256Digest::try_new(FAKE_SHA_C).unwrap(),
            instructions: Some("do the thing".into()),
            source: None,
            hosts: Vec::new(),
            plugins: Vec::new(),
            frontmatter: None,
        }],
        rules: vec![RuleEntry {
            id: MarketplaceRuleId::try_new("rule_one").unwrap(),
            name: RuleName::try_new("Rule One").unwrap(),
            description: "first rule".into(),
            file_path: "/rules/one.md".into(),
            tags: vec!["git".into()],
            sha256: Sha256Digest::try_new(FAKE_SHA_C).unwrap(),
            instructions: "never force-push".into(),
            hosts: Vec::new(),
            plugins: Vec::new(),
            publication: None,
        }],
        agents: vec![AgentEntry {
            id: AgentId::new("agent_one"),
            name: AgentName::try_new("agent-one").unwrap(),
            display_name: "Agent One".into(),
            description: "primary agent".into(),
            version: "1.0.0".into(),
            endpoint: "/api/v1/agents/agent_one".into(),
            enabled: true,
            is_default: true,
            is_primary: true,
            provider: Some(systemprompt_identifiers::ProviderId::new("anthropic")),
            model: Some(systemprompt_identifiers::ModelId::new("claude-opus")),
            mcp_servers: systemprompt_models::plugin::PluginComponentRef {
                include: vec!["github".into()],
                ..Default::default()
            },
            skills: systemprompt_models::plugin::PluginComponentRef {
                include: vec!["skill_one".into()],
                ..Default::default()
            },
            tags: vec!["prod".into()],
            system_prompt: Some("be helpful".into()),
            plugin: None,
            tools: Default::default(),
            eager: Default::default(),
        }],
        hooks: vec![],
        managed_mcp_servers: vec![ManagedMcpServer {
            id: systemprompt_identifiers::McpServerId::try_new("github")
                .expect("valid McpServerId"),
            name: McpServerId::try_new("github").unwrap(),
            url: ValidatedUrl::try_from("https://mcp.example.com/github").unwrap(),
            transport: Some("http".into()),
            headers: None,
            oauth: Some(true),
            tool_policy: None,
            toolsets: Vec::new(),
        }],
        revocations: vec!["revoked_one".into()],
        enabled_hosts: vec![],
        host_model_protocols: Default::default(),
        host_extensions: Default::default(),
        artifacts: vec![ArtifactEntry {
            id: LibraryArtifactId::try_new("opportunities").unwrap(),
            name: "Opportunities".into(),
            description: "pipeline table".into(),
            version: "2".into(),
            mcp_tools: vec!["mcp__salesforce__query_opportunities".into()],
            content: "<table></table>".into(),
            starred: true,
            sha256: Sha256Digest::try_new(FAKE_SHA_A).unwrap(),
            plugins: Vec::new(),
        }],
        allow_claude_ai_connectors: false,
        desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
        auto_update: Default::default(),
        allow_user_disable: false,
        branding: None,
        bridge_versions: None,
        diagnostics: Vec::new(),
        marketplaces: Vec::new(),
        members: None,
    }
}

fn manifest_keys() -> SigningKeys {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(SEED_B64)
        .expect("test seed must decode");
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&raw);
    SigningKeys::new(
        systemprompt_test_fixtures::test_key(systemprompt_test_fixtures::AUTHORITY_KEY_INDEX),
        &seed,
    )
    .expect("build signing keys from the seed")
}

fn sealed_envelope(manifest: &SignedManifest) -> SignedManifestEnvelope {
    let payload = manifest_signing::canonicalize(manifest).expect("canonicalize manifest");
    let keys = manifest_keys();
    let signature = keys.sign_manifest_bytes(payload.as_bytes());
    SignedManifestEnvelope {
        payload,
        signatures: vec![EnvelopeSignature {
            alg: ManifestSigAlg::Ed25519,
            key_id: key_id_for_pubkey(&keys.manifest_pubkey_b64()),
            sig_b64: signature.clone(),
        }],
        signature: ManifestSignature::new(signature),
    }
}

#[test]
fn canonicalize_is_deterministic() {
    let manifest = sample_manifest();

    let first = manifest_signing::canonicalize(&manifest).expect("first canonicalize");
    let second = manifest_signing::canonicalize(&manifest).expect("second canonicalize");

    assert_eq!(first, second, "JCS canonical bytes must be deterministic");
}

#[test]
fn jcs_output_sorts_keys_alphabetically() {
    let manifest = sample_manifest();
    let bytes = manifest_signing::canonicalize(&manifest).expect("canonicalize");

    let agents = bytes.find("\"agents\"").expect("agents key present");
    let issued = bytes.find("\"issued_at\"").expect("issued_at key present");
    let manifest_version = bytes
        .find("\"manifest_version\"")
        .expect("manifest_version key present");
    let revocations = bytes
        .find("\"revocations\"")
        .expect("revocations key present");
    let user_id = bytes.find("\"user_id\"").expect("user_id key present");

    assert!(agents < issued, "agents must precede issued_at");
    assert!(
        issued < manifest_version,
        "issued_at must precede manifest_version"
    );
    assert!(
        manifest_version < revocations,
        "manifest_version must precede revocations"
    );
    assert!(revocations < user_id, "revocations must precede user_id");
}

#[test]
fn sign_bytes_round_trips_through_verifier() {
    let pubkey = manifest_keys().manifest_pubkey_b64();

    let envelope = sealed_envelope(&sample_manifest());
    verify_envelope(&envelope, &pubkey).expect("signature must verify against published pubkey");
}

#[test]
fn a_manifest_with_host_extensions_round_trips_through_seal_and_verify() {
    use systemprompt_identifiers::ExtensionId;

    let pubkey = manifest_keys().manifest_pubkey_b64();
    let extension = |id: &str| ExtensionId::try_new_slug(id).expect("kebab-case extension id");
    let mut manifest = sample_manifest();
    manifest.enabled_hosts = vec![systemprompt_identifiers::HostId::new("harness")];
    manifest.host_extensions = [(
        systemprompt_identifiers::HostId::new("harness"),
        vec![extension("drive"), extension("brain")],
    )]
    .into_iter()
    .collect();

    let envelope = sealed_envelope(&manifest);
    assert!(
        envelope
            .payload
            .contains(r#""host_extensions":{"harness":["drive","brain"]}"#),
        "the signed bytes carry the map: {}",
        envelope.payload
    );
    verify_envelope(&envelope, &pubkey).expect("the signature covers host_extensions");
    let read: SignedManifest =
        serde_json::from_str(&envelope.payload).expect("the signed payload parses");
    assert_eq!(read.host_extensions, manifest.host_extensions);

    let mut bare = manifest.clone();
    bare.host_extensions.clear();
    let without = sealed_envelope(&bare);
    assert!(!without.payload.contains("host_extensions"));
    assert_ne!(
        envelope.signature, without.signature,
        "the map is part of what is signed"
    );

    let mut forged = envelope.clone();
    forged.payload = forged
        .payload
        .replace(r#"["drive","brain"]"#, r#"["drive"]"#);
    assert_ne!(forged.payload, envelope.payload);
    assert!(
        verify_envelope(&forged, &pubkey).is_err(),
        "an extension list edited after signing does not verify"
    );
}

#[test]
fn an_absent_member_policy_leaves_the_signed_bytes_unchanged() {
    let pubkey = manifest_keys().manifest_pubkey_b64();
    let manifest = sample_manifest();
    assert!(manifest.members.is_none());
    let envelope = sealed_envelope(&manifest);
    assert!(!envelope.payload.contains("\"members\""));

    let mut before_the_field =
        serde_json::to_value(&manifest).expect("the manifest serialises to a value");
    before_the_field
        .as_object_mut()
        .expect("the manifest is an object")
        .remove("members");
    let earlier_payload =
        manifest_signing::canonicalize(&before_the_field).expect("canonicalize value");
    assert_eq!(
        earlier_payload, envelope.payload,
        "the canonical form without a policy is the form signed before the field existed"
    );
    let earlier = SignedManifestEnvelope {
        payload: earlier_payload,
        signature: envelope.signature.clone(),
        signatures: envelope.signatures.clone(),
    };
    verify_envelope(&earlier, &pubkey).expect("an earlier signature still verifies");
    let read: SignedManifest =
        serde_json::from_str(&earlier.payload).expect("an earlier payload parses");
    assert!(read.members.is_none());
}

#[test]
fn a_member_policy_is_part_of_what_is_signed() {
    use systemprompt_identifiers::PhoneFeatureId;
    use systemprompt_models::bridge::manifest::{FeatureRule, PhoneMemberPolicy};

    let pubkey = manifest_keys().manifest_pubkey_b64();
    let mut manifest = sample_manifest();
    let bare = sealed_envelope(&manifest);
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("approvals"), FeatureRule::Required)])
            .expect("a valid policy");
    manifest.members = Some(policy.clone());
    let envelope = sealed_envelope(&manifest);
    assert!(envelope.payload.contains("\"members\""));
    assert_ne!(envelope.signature, bare.signature);
    verify_envelope(&envelope, &pubkey).expect("the signature covers members");
    let read: SignedManifest = serde_json::from_str(&envelope.payload).expect("parses");
    assert_eq!(read.members, Some(policy));
}

#[test]
fn tamper_with_payload_breaks_signature() {
    let pubkey = manifest_keys().manifest_pubkey_b64();

    let manifest = sample_manifest();
    let mut envelope = sealed_envelope(&manifest);
    let tampered_user = unique_user_id("tampered");
    envelope.payload = envelope
        .payload
        .replace(manifest.user_id.as_str(), tampered_user.as_str());

    let result = verify_envelope(&envelope, &pubkey);
    assert!(result.is_err(), "tampered payload must fail verification");
}
