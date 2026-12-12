use serde_json::json;
use systemprompt_governance::authz::types::{Decision, DenyReason};
use systemprompt_governance::policy::secrets::{SecretHit, SecretScanner};
use systemprompt_governance::policy::{
    AccessScope, AgentScope, GovernanceConfig, GovernanceEngine, GovernedInput, GovernedTarget,
    McpToolInput, PolicyContext,
};
use systemprompt_identifiers::{CallId, McpToolName, SessionId, UserId};

fn engine(yaml: &str) -> GovernanceEngine {
    let config = GovernanceConfig::parse(yaml).expect("valid test governance YAML");
    GovernanceEngine::from_config(
        &config,
        &systemprompt_governance::policy::PolicyCatalog::builtin(),
        Some(crate::offline_rate_windows()),
    )
    .expect("registered test governance policies")
}

fn scanner(yaml: &str) -> SecretScanner {
    let value: serde_yaml::Value = serde_yaml::from_str(yaml).unwrap();
    SecretScanner::from_policy_yaml(&value).unwrap()
}

fn entropy_only() -> SecretScanner {
    scanner("patterns: []\n")
}

fn detect_secrets(input: &GovernedInput) -> Option<SecretHit> {
    entropy_only().detect(input)
}

fn scan_str_for_secret(text: &str) -> Option<String> {
    detect_secrets(&GovernedInput::prompt_text(text.to_owned())).map(|hit| hit.redacted)
}

struct Call {
    session: SessionId,
    user: UserId,
    call: CallId,
}

impl Call {
    fn new(user: &str) -> Self {
        Self {
            session: SessionId::generate(),
            user: UserId::new(user),
            call: CallId::generate(),
        }
    }

    fn ctx<'a>(
        &'a self,
        target: &GovernedTarget,
        scope: AccessScope,
        input: &'a GovernedInput,
    ) -> PolicyContext<'a> {
        PolicyContext {
            target: target.clone(),
            agent_scope: AgentScope::User {
                user_id: self.user.clone(),
            },
            access_scope: scope,
            roles: &[],
            session_id: &self.session,
            user_id: &self.user,
            input,
            call_id: &self.call,
            rate_counts: &NO_RATE_COUNTS,
        }
    }
}

fn tool(name: &str) -> GovernedTarget {
    GovernedTarget::Tool {
        tool: McpToolName::try_new(name).expect("valid McpToolName"),
    }
}

fn args(v: serde_json::Value) -> GovernedInput {
    GovernedInput::tool_arguments(McpToolInput::new(v))
}

// --- secret scanner ---

#[test]
fn a_prefixless_base64_key_is_caught_by_the_entropy_detector() {
    let input = GovernedInput::prompt_text(
        "PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM here is my api key".to_owned(),
    );
    let hit = detect_secrets(&input).expect("entropy detector must fire");
    assert_eq!(hit.pattern.id, "high-entropy-token");
    assert!(hit.redacted.ends_with("...[REDACTED]"));
    assert!(!hit.redacted.contains("FIyuuM"));
}

// Why: a protobuf record id returned by a Salesforce MCP tool. Structurally a
// serialised message, not key material.
const PROTOBUF_TOOL_PAYLOAD: &str =
    "CAISLwoLaGVsbG8gd29ybGQSC2NvbnRhY3QtaWQxGhNSb3NlIEdvbnphbGV6IE93bmVy";

#[test]
fn a_serialised_protobuf_payload_is_not_reported_as_a_credential() {
    let input =
        GovernedInput::prompt_text(format!("tool returned {PROTOBUF_TOOL_PAYLOAD} for you"));
    assert!(
        detect_secrets(&input).is_none(),
        "structured tool output must not read as key material"
    );
}

#[test]
fn a_base64_json_envelope_is_not_reported_as_a_credential() {
    let envelope = "eyJ1c2VyIjoiZWR3YXJkIiwicm9sZSI6ImFkbWluIiwidGVuYW50IjoiYXN0b3VuZCJ9";
    assert!(
        scan_str_for_secret(envelope).is_none(),
        "base64-encoded JSON must not read as key material"
    );
}

#[test]
fn the_entropy_allowlist_suppresses_a_named_token_shape() {
    let text = "PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM";
    let allowlisted = scanner("patterns: []\nentropy:\n  allowlist: ['^PHL']\n");
    let input = GovernedInput::prompt_text(text.to_owned());
    assert!(detect_secrets(&input).is_some(), "unconfigured, it fires");
    assert!(
        allowlisted.detect(&input).is_none(),
        "an allowlisted shape is exempt"
    );
}

#[test]
fn disabling_entropy_with_no_patterns_is_a_clean_scan() {
    let disabled = scanner("patterns: []\nentropy:\n  enabled: false\n");
    let prefixless = GovernedInput::prompt_text(
        "PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM here is my api key".to_owned(),
    );
    assert!(disabled.detect(&prefixless).is_none());

    let vendor_shaped = GovernedInput::prompt_text("AKIAIOSFODNN7EXAMPLE".to_owned());
    assert!(disabled.detect(&vendor_shaped).is_none());
}

#[test]
fn an_absent_entropy_block_keeps_the_built_in_behaviour() {
    let yaml =
        "governance:\n  policies:\n    - id: secret_scan\n      enabled: true\n      mode: warn\n";
    let engine = engine(yaml);
    let call = Call::new("u1");
    let input = GovernedInput::prompt_text(
        "PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM here is my api key".to_owned(),
    );
    let target = tool("read_file");
    let evaluation = engine.evaluate(&call.ctx(&target, AccessScope::Unknown, &input));
    assert!(
        matches!(evaluation.decision, Decision::Allow { .. }),
        "entropy alone must remain observational"
    );
}

#[test]
fn a_configured_entropy_allowlist_reaches_the_policy() {
    let yaml = "governance:\n  policies:\n    - id: secret_scan\n      enabled: true\n      mode: \
                warn\n      entropy:\n        allowlist:\n          - '^PHL'\n";
    let engine = engine(yaml);
    let call = Call::new("u1");
    let input = GovernedInput::prompt_text(
        "PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM here is my api key".to_owned(),
    );
    let target = tool("read_file");
    let evaluation = engine.evaluate(&call.ctx(&target, AccessScope::Unknown, &input));
    assert!(
        matches!(evaluation.decision, Decision::Allow { .. }),
        "the allowlist must reach the policy from YAML"
    );
}

#[test]
fn arbitrary_configured_patterns_compile() {
    let scanner = scanner(
        "patterns:\n  - id: internal-key\n    name: Internal Key\n    regex: 'XINT-[0-9]{8}'\n",
    );
    assert_eq!(scanner.pattern_count(), 1);
}

#[test]
fn invalid_pattern_definitions_fail_engine_startup() {
    for patterns in [
        "- {id: duplicate, name: One, regex: x}\n        - {id: duplicate, name: Two, regex: y}",
        "- {id: broken, name: Broken, regex: '['}",
        "- {id: empty, name: Empty, regex: 'x*'}",
        "- {id: capture, name: Capture, regex: 'x+', secret_capture: missing}",
        "- {id: field, name: Field, regex: '.+', field: password}",
    ] {
        let yaml = format!(
            "governance:\n  policies:\n    - id: secret_scan\n      patterns:\n        {patterns}\n"
        );
        if let Ok(config) = GovernanceConfig::parse(&yaml) {
            assert!(
                GovernanceEngine::from_config(
                    &config,
                    &systemprompt_governance::policy::PolicyCatalog::builtin(),
                    Some(crate::offline_rate_windows())
                )
                .is_err(),
                "{yaml}"
            );
        }
    }
}

// Why: fixtures are assembled at runtime so no credential-shaped literal
// exists in the source — GitHub push protection scans this file too.
#[test]
fn configured_regex_and_structured_field_patterns_match_without_vendor_knowledge() {
    let scanner = scanner(
        "patterns:\n  - id: internal-key\n    name: Internal Key\n    regex: 'XINT-(?P<value>[0-9]{8})'\n    secret_capture: value\n  - id: deployment-secret\n    name: Deployment Secret\n    field: deploy_secret\n    regex: '.+'\n    redact_whole_value: true\nentropy:\n  enabled: false\n",
    );
    let text = GovernedInput::prompt_text("XINT-12345678".to_owned());
    assert_eq!(scanner.detect(&text).unwrap().pattern.id, "internal-key");
    let structured = args(json!({"deploy_secret": "opaque-value"}));
    assert_eq!(
        scanner.detect(&structured).unwrap().pattern.id,
        "deployment-secret"
    );
    assert!(
        scanner
            .detect(&args(json!({"note": "opaque-value"})))
            .is_none()
    );
}

#[test]
fn engine_evaluation_and_exposed_scanner_share_one_catalog() {
    let yaml = "governance:\n  policies:\n    - id: secret_scan\n      patterns:\n        - id: shared-key\n          name: Shared Key\n          regex: 'XSHARED-[0-9]+'\n";
    let engine = engine(yaml);
    let input = GovernedInput::prompt_text("XSHARED-1234".to_owned());
    assert_eq!(
        engine
            .secret_scanner()
            .unwrap()
            .detect(&input)
            .unwrap()
            .pattern
            .id,
        "shared-key"
    );
    let call = Call::new("u-shared-catalog");
    let evaluation = engine.evaluate(&call.ctx(&tool("write_note"), AccessScope::User, &input));
    assert!(matches!(
        evaluation.decision,
        Decision::Deny {
            reason: DenyReason::SecretLeak { ref pattern_id, .. }
        } if pattern_id.as_str() == "shared-key"
    ));
}

#[test]
fn prose_fragments_and_benign_urls_do_not_match() {
    for text in [
        "keys start with sk-ant- and AKIA is the AWS marker",
        "connect to redis://localhost:6379 and mysql://db.local/app",
        "the SG. abbreviation, a key-value store, and password= as a concept",
        "postgresql://readonly@db.internal/metrics",
    ] {
        assert!(
            scan_str_for_secret(text).is_none(),
            "false positive on: {text}"
        );
    }
}

#[test]
fn shas_uuids_and_identifiers_do_not_trip_the_entropy_detector() {
    for text in [
        "commit c0196f2a4b8d9e1f2a3b4c5d6e7f8091a2b3c4d5 on main",
        "trace 03f06137-5eb1-4ed9-9b0b-ee6899baa5fa completed",
        "call list_requests_paged_with_total_and_filters_applied please",
        "https://example.com/docs/getting-started/installation-guide-linux",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA1aB",
    ] {
        assert!(
            scan_str_for_secret(text).is_none(),
            "false positive on: {text}"
        );
    }
}

// Why: `/` is a token character, so an absolute path is scored whole. A macOS
// `$TMPDIR` carries a 30-char random segment and the uppercase `/T/` the
// detector demands, and Claude Code puts those paths in its system prompt.
// The first fixture is a measured 0.8142 shape; the second a 0.7646 shape
// that differs only in its random segment.
#[test]
fn macos_temp_paths_do_not_trip_the_entropy_detector() {
    for text in [
        "/var/folders/zz/8k2m4x1s7dq9_p0lrb3nvxrm0000gn/T/",
        "/var/folders/_n/grm3gff51ngcg3n71m8k0ms40000gn/T",
        "cwd is /private/var/folders/zz/8k2m4x1s7dq9_p0lrb3nvxrm0000gn/T/claude-shell",
        "/Users/victorperis/Library/Application/T1/aB3kZ9qX2mW7pL4nR8vY",
    ] {
        assert!(
            scan_str_for_secret(text).is_none(),
            "false positive on: {text}"
        );
    }
}

// Why: exonerating a path wholesale would let key material hide in one of its
// segments, so the path check clears a token only when no single segment is
// itself credential-shaped. These must still be reported.
#[test]
fn secrets_embedded_in_path_shaped_tokens_are_still_reported() {
    for text in [
        "/var/folders/zz/T/wY3kQ9mZ2xV8pL5nR7tJ4bF6cH0dG1sA8eU3iO9yK2w",
        "/tmp/AKIAIOSFODNN7EXAMPLE/wJalrXUtnFEMI0K7MDENGbPxRfiCYEXAMPLEKEY",
    ] {
        assert!(
            scan_str_for_secret(text).is_some(),
            "missed a secret in: {text}"
        );
    }
}

// Why: SRI integrity hashes are public metadata that ride along in page
// markup and tool content; each is dense base64 behind an `algo-` prefix and
// must not deny a request whose forwarded surface carries one.
#[test]
fn sri_integrity_hashes_do_not_trip_the_entropy_detector() {
    for text in [
        "sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=",
        "sha384-+mbV2IY1Zk/X1p/nWllGySJSUN8uMs+gUAN10Or95UBH0fpj6GfKgPmgC5EXieXG",
        "sha512-z4PhNX7vuL3xVChQ1m2AB9Yg5AULVxXcg/SpIdNs6c5H0NE8XYXysP+DGNKHfuwvY7kxvUdBeoGlODJ6+SfaPg==",
        "integrity=\"sha384-+mbV2IY1Zk/X1p/nWllGySJSUN8uMs+gUAN10Or95UBH0fpj6GfKgPmgC5EXieXG\"",
    ] {
        assert!(
            scan_str_for_secret(text).is_none(),
            "false positive on: {text}"
        );
    }
}

// Why: the digest exoneration is length-verified, not prefix-trusted — a
// credential smuggled behind `sha384-` decodes to the wrong byte count and
// must still be reported.
#[test]
fn a_digest_prefix_with_a_wrong_length_payload_still_denies() {
    let smuggled = "sha384-PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM";
    let hit = scan_str_for_secret(smuggled);
    assert!(
        hit.is_some(),
        "a 32-byte payload behind a sha384 prefix is not a sha384 digest"
    );
}

#[test]
fn a_mixed_alphabet_credential_shaped_token_still_denies() {
    let token = "PHL+ERIbxzlQOeii-RybQwgV7GvYmIclsJe1zsFIyuuM";
    assert!(
        scan_str_for_secret(token).is_some(),
        "mixing base64 alphabets must not launder a credential-shaped token"
    );
}

#[test]
fn a_mistyped_entropy_tunable_falls_back_to_the_default_loudly() {
    let yaml = "governance:\n  policies:\n    - id: secret_scan\n      enabled: true\n      mode: \
                warn\n      entropy:\n        threshold: not-a-number\n";
    let engine = engine(yaml);
    let call = Call::new("u1");
    let input = GovernedInput::prompt_text(
        "PHL+ERIbxzlQOeiiRybQwgV7GvYmIclsJe1zsFIyuuM here is my api key".to_owned(),
    );
    let target = tool("read_file");
    let evaluation = engine.evaluate(&call.ctx(&target, AccessScope::Unknown, &input));
    assert!(
        matches!(evaluation.decision, Decision::Allow { .. }),
        "a typo must not promote entropy observations to blocking"
    );
}

// --- secret_scan policy ---

#[test]
fn secret_scan_denies_a_credential_in_tool_arguments() {
    let e = engine(
        "governance:\n  policies:\n    - id: secret_scan\n      patterns:\n        - id: github-token-classic\n          name: GitHub Token\n          regex: '\\bghp_[A-Za-z0-9]{36,}'\n",
    );
    let call = Call::new("u-secret");
    let input = args(json!({ "content": "token ghp_AbCdEfGhIjKlMnOpQrStUvWxYz0123456789" }));
    let evaluation = e.evaluate(&call.ctx(&tool("write_note"), AccessScope::User, &input));
    assert!(matches!(
        &evaluation.decision,
        Decision::Deny {
            reason: DenyReason::SecretLeak { pattern_id, .. }
        } if pattern_id.as_str() == "github-token-classic"
    ));
}

#[test]
fn secret_scan_denies_on_an_arbitrary_configured_regex() {
    let e = engine(
        "governance:\n  policies:\n    - id: secret_scan\n      patterns:\n        - id: demo-key\n          name: Demo Key\n          regex: 'XDEMO-[0-9]+'\n",
    );
    let call = Call::new("u-extra");
    let input = args(json!({ "note": "XDEMO-1234" }));
    let evaluation = e.evaluate(&call.ctx(&tool("write_note"), AccessScope::User, &input));
    assert!(matches!(
        &evaluation.decision,
        Decision::Deny {
            reason: DenyReason::SecretLeak { pattern_id, .. }
        } if pattern_id.as_str() == "demo-key"
    ));
}

#[test]
fn secret_scan_allows_clean_input() {
    let e = engine("governance:\n  policies:\n    - id: secret_scan\n      mode: warn\n");
    let call = Call::new("u-clean");
    let input = args(json!({ "path": "/tmp/notes.txt" }));
    let evaluation = e.evaluate(&call.ctx(&tool("read_file"), AccessScope::User, &input));
    assert!(matches!(evaluation.decision, Decision::Allow { .. }));
}

// --- scope_check policy ---

#[test]
fn scope_check_denies_admin_prefixed_tools_for_plain_users() {
    let e = engine("governance:\n  policies:\n    - id: scope_check\n");
    let call = Call::new("u-scope");
    let input = args(json!({}));
    let evaluation = e.evaluate(&call.ctx(
        &tool("mcp__systemprompt__users_delete"),
        AccessScope::User,
        &input,
    ));
    assert!(matches!(
        &evaluation.decision,
        Decision::Deny {
            reason: DenyReason::ScopeViolation { required, .. }
        } if *required == AccessScope::Admin
    ));
}

#[test]
fn scope_check_admin_scope_short_circuits_to_allow() {
    let e = engine("governance:\n  policies:\n    - id: scope_check\n");
    let call = Call::new("u-admin");
    let input = args(json!({}));
    let evaluation = e.evaluate(&call.ctx(
        &tool("mcp__systemprompt__users_delete"),
        AccessScope::Admin,
        &input,
    ));
    assert!(matches!(evaluation.decision, Decision::Allow { .. }));
}

#[test]
fn scope_check_allows_prompt_targets() {
    let e = engine("governance:\n  policies:\n    - id: scope_check\n");
    let call = Call::new("u-prompt");
    let input = GovernedInput::prompt_text("hello".to_owned());
    let evaluation = e.evaluate(&call.ctx(&GovernedTarget::Prompt, AccessScope::Unknown, &input));
    assert!(matches!(evaluation.decision, Decision::Allow { .. }));
}

#[test]
fn scope_check_honours_configured_prefixes() {
    let e = engine(
        "governance:\n  policies:\n    - id: scope_check\n      admin_only_prefixes:\n        - \"mcp__custom__\"\n",
    );
    let call = Call::new("u-custom");
    let input = args(json!({}));
    let denied = e.evaluate(&call.ctx(&tool("mcp__custom__wipe"), AccessScope::User, &input));
    assert!(matches!(denied.decision, Decision::Deny { .. }));
    let allowed =
        e.evaluate(&call.ctx(&tool("mcp__systemprompt__list"), AccessScope::User, &input));
    assert!(matches!(allowed.decision, Decision::Allow { .. }));
}

#[test]
fn scope_check_admits_admin_member_on_an_admin_only_prefix() {
    let e = engine("governance:\n  policies:\n    - id: scope_check\n");
    let call = Call::new("u-admin-member");
    let input = args(json!({}));
    let evaluation = e.evaluate(&call.ctx(
        &tool("mcp__systemprompt__crm_list"),
        AccessScope::AdminMember,
        &input,
    ));
    assert!(matches!(evaluation.decision, Decision::Allow { .. }));
}

#[test]
fn scope_check_refuses_a_plain_user_where_admin_member_passes() {
    let e = engine("governance:\n  policies:\n    - id: scope_check\n");
    let call = Call::new("u-plain");
    let input = args(json!({}));
    let evaluation = e.evaluate(&call.ctx(
        &tool("mcp__systemprompt__crm_list"),
        AccessScope::User,
        &input,
    ));
    assert!(matches!(
        &evaluation.decision,
        Decision::Deny {
            reason: DenyReason::ScopeViolation { required, .. }
        } if *required == AccessScope::Admin
    ));
}

#[test]
fn the_admin_member_access_scope_has_one_wire_string() {
    assert_eq!(AccessScope::AdminMember.as_str(), "admin:member");
    assert_eq!(
        "admin:member".parse::<AccessScope>().expect("parses"),
        AccessScope::AdminMember
    );
}

// --- tool_blocklist policy ---

#[test]
fn tool_blocklist_denies_destructive_names_for_non_admin() {
    let e = engine("governance:\n  policies:\n    - id: tool_blocklist\n");
    let call = Call::new("u-block");
    let input = args(json!({}));
    let evaluation = e.evaluate(&call.ctx(&tool("delete_everything"), AccessScope::User, &input));
    assert!(matches!(
        &evaluation.decision,
        Decision::Deny {
            reason: DenyReason::ToolBlocked { list_id, .. }
        } if list_id == "delete"
    ));
}

#[test]
fn tool_blocklist_admin_bypasses_the_list() {
    let e = engine("governance:\n  policies:\n    - id: tool_blocklist\n");
    let call = Call::new("u-block-admin");
    let input = args(json!({}));
    let evaluation = e.evaluate(&call.ctx(&tool("delete_everything"), AccessScope::Admin, &input));
    assert!(matches!(evaluation.decision, Decision::Allow { .. }));
}

// --- rate_limit policy ---

const RATE_LIMIT_2: &str = "governance:\n  policies:\n    - id: rate_limit\n      requests_per_window: 2\n      window_secs: 60\n";

fn rate_decision(
    e: &GovernanceEngine,
    counts: &systemprompt_governance::policy::RateCounts,
) -> Decision {
    let session = SessionId::generate();
    let user = UserId::new("u-rate");
    let input = args(json!({}));
    let call = CallId::generate();
    let ctx = PolicyContext {
        target: tool("read_file"),
        agent_scope: AgentScope::User {
            user_id: user.clone(),
        },
        access_scope: AccessScope::User,
        roles: &[],
        session_id: &session,
        user_id: &user,
        input: &input,
        call_id: &call,
        rate_counts: counts,
    };
    e.evaluate(&ctx).decision
}

fn counts_at(position: u64) -> systemprompt_governance::policy::RateCounts {
    systemprompt_governance::policy::RateCounts::charged([(
        systemprompt_identifiers::PolicyId::new("rate_limit"),
        position,
    )])
}

#[test]
fn rate_limit_allows_positions_up_to_the_limit() {
    let e = engine(RATE_LIMIT_2);
    assert!(matches!(
        rate_decision(&e, &counts_at(1)),
        Decision::Allow { .. }
    ));
    assert!(matches!(
        rate_decision(&e, &counts_at(2)),
        Decision::Allow { .. }
    ));
}

#[test]
fn rate_limit_denies_the_position_past_the_limit() {
    let e = engine(RATE_LIMIT_2);
    assert!(matches!(
        rate_decision(&e, &counts_at(3)),
        Decision::Deny {
            reason: DenyReason::RateLimitExceeded { .. }
        }
    ));
}

#[test]
fn rate_limit_fails_closed_without_a_charged_count() {
    let e = engine(RATE_LIMIT_2);
    assert!(matches!(
        rate_decision(&e, &NO_RATE_COUNTS),
        Decision::Deny {
            reason: DenyReason::PolicyViolation { .. }
        }
    ));
}

mod require_approval {
    use super::{Call, args, engine, tool};
    use systemprompt_governance::authz::types::Decision;
    use systemprompt_governance::policy::{
        AccessScope, ApprovalSettings, ChainEntryResult, GovernanceConfig, GovernanceEngine,
        GovernanceEngineError,
    };

    const HOLDS_NOTE_ADD: &str = r"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns: ['note_add', 'channel_post']
    exempt_scopes: ['admin']
";

    #[test]
    fn a_matching_tool_is_held_not_denied() {
        let call = Call::new("sales");
        let input = args(serde_json::json!({"body": "hi"}));
        let target = tool("mcp__odoo__note_add");
        let evaluation =
            engine(HOLDS_NOTE_ADD).evaluate(&call.ctx(&target, AccessScope::User, &input));

        assert!(
            matches!(evaluation.decision, Decision::Pending { .. }),
            "expected a hold, got {:?}",
            evaluation.decision
        );
    }

    #[test]
    fn a_hold_is_traced_as_hold_rather_than_fail() {
        let call = Call::new("sales");
        let input = args(serde_json::json!({}));
        let target = tool("mcp__odoo__channel_post");
        let evaluation =
            engine(HOLDS_NOTE_ADD).evaluate(&call.ctx(&target, AccessScope::User, &input));

        // Why assert this separately: the audit row's `policy` column is
        // resolved by finding the Hold entry. If a hold were traced as Fail it
        // would be indistinguishable from a denial in every dashboard.
        assert!(
            evaluation
                .chain
                .iter()
                .any(|e| e.result == ChainEntryResult::Hold),
            "expected a Hold entry in the trace, got {:?}",
            evaluation.chain
        );
    }

    const EXTERNAL_ONLY: &str = r#"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns:
    - channel_post
    - tool: email_send
      name: external_recipient
      when:
      - path: to
        op: domain_suffix
        values: ["systemprompt.io"]
        negate: true
        match: any
    - tool: crm_lead_write
      name: high_value_deal
      when:
      - path: expected_revenue
        op: gt
        value: 50000
    exempt_scopes: ['admin']
"#;

    // Every operator the schema accepts, each on its own tool, so a failure
    // names which comparison is wrong rather than which rule happened to fire.
    const EVERY_OPERATOR: &str = r#"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns:
    - tool: glob_tool
      name: glob_rule
      when:
      - path: target
        op: glob
        values: ["prod-*-db"]
    - tool: contains_tool
      name: contains_rule
      when:
      - path: body
        op: contains
        values: ["password"]
    - tool: prefix_tool
      name: prefix_rule
      when:
      - path: key
        op: prefix
        values: ["sk_live"]
    - tool: suffix_tool
      name: suffix_rule
      when:
      - path: file
        op: suffix
        values: [".pem"]
    - tool: lt_tool
      name: lt_rule
      when:
      - path: balance
        op: lt
        value: 0
    - tool: lte_tool
      name: lte_rule
      when:
      - path: retries
        op: lte
        value: 3
    - tool: gte_tool
      name: gte_rule
      when:
      - path: severity
        op: gte
        value: 7
    - tool: exists_tool
      name: exists_rule
      when:
      - path: override_reason
        op: exists
    exempt_scopes: ['admin']
"#;

    fn verdict(yaml: &str, name: &str, arguments: serde_json::Value) -> Decision {
        let call = Call::new("sales");
        let input = args(arguments);
        let target = tool(name);
        engine(yaml)
            .evaluate(&call.ctx(&target, AccessScope::User, &input))
            .decision
    }

    fn held_rule(decision: &Decision) -> String {
        match decision {
            Decision::Pending { reason } => format!("{reason:?}"),
            other => panic!("expected a hold, got {other:?}"),
        }
    }

    fn held(name: &str, arguments: serde_json::Value) -> bool {
        matches!(
            verdict(EVERY_OPERATOR, &format!("mcp__ops__{name}"), arguments),
            Decision::Pending { .. }
        )
    }

    // Why: `*` must span a run of characters and `?` exactly one. A glob that
    // silently anchored, or matched across a separator it should not, would
    // quietly widen or narrow which resources need approval.
    #[test]
    fn glob_spans_a_wildcard_run_and_matches_the_whole_value() {
        assert!(held(
            "glob_tool",
            serde_json::json!({"target": "prod-eu-db"})
        ));
        assert!(held("glob_tool", serde_json::json!({"target": "prod--db"})));
        assert!(
            !held(
                "glob_tool",
                serde_json::json!({"target": "prod-eu-db-replica"})
            ),
            "the pattern is anchored at both ends, so a longer name is a different resource"
        );
        assert!(!held(
            "glob_tool",
            serde_json::json!({"target": "staging-eu-db"})
        ));
    }

    // Why: every string comparison lowercases both sides. A case-sensitive
    // check would let `Password` or `SK_LIVE` walk past a rule that names the
    // lowercase form.
    #[test]
    fn string_comparisons_ignore_case_on_both_sides() {
        assert!(held(
            "contains_tool",
            serde_json::json!({"body": "my PASSWORD is"})
        ));
        assert!(held(
            "prefix_tool",
            serde_json::json!({"key": "SK_LIVE_abc"})
        ));
        assert!(held("suffix_tool", serde_json::json!({"file": "key.PEM"})));
        assert!(held(
            "glob_tool",
            serde_json::json!({"target": "PROD-EU-DB"})
        ));
    }

    #[test]
    fn contains_prefix_and_suffix_test_the_position_they_name() {
        assert!(
            !held("prefix_tool", serde_json::json!({"key": "not_sk_live_abc"})),
            "prefix must anchor at the start, or it is just contains"
        );
        assert!(
            !held("suffix_tool", serde_json::json!({"file": "key.pem.bak"})),
            "suffix must anchor at the end, or a renamed file escapes the rule"
        );
        assert!(
            held(
                "contains_tool",
                serde_json::json!({"body": "a password here"})
            ),
            "contains matches anywhere, which is the point of it"
        );
    }

    // Why: these are the boundary the operator is named for. `lte` including
    // its threshold and `lt` excluding it is the whole difference between them,
    // and an off-by-one here changes which calls run unattended.
    #[test]
    fn the_numeric_operators_sit_on_the_right_side_of_their_boundary() {
        assert!(held("lt_tool", serde_json::json!({"balance": -1})));
        assert!(
            !held("lt_tool", serde_json::json!({"balance": 0})),
            "lt excludes its threshold"
        );

        assert!(held("lte_tool", serde_json::json!({"retries": 3})));
        assert!(
            !held("lte_tool", serde_json::json!({"retries": 4})),
            "lte includes its threshold and nothing above it"
        );

        assert!(held("gte_tool", serde_json::json!({"severity": 7})));
        assert!(
            !held("gte_tool", serde_json::json!({"severity": 6})),
            "gte includes its threshold and nothing below it"
        );
    }

    // Why: `exists` is about presence, not content. It must hold for a value
    // that would read as absent in any other sense — empty, zero, false, null —
    // because the caller did supply the field.
    #[test]
    fn exists_holds_on_presence_alone_whatever_the_value() {
        for value in [
            serde_json::json!(""),
            serde_json::json!(0),
            serde_json::json!(false),
            serde_json::json!(null),
        ] {
            assert!(
                held("exists_tool", serde_json::json!({"override_reason": value})),
                "a supplied {value} is still a supplied field"
            );
        }
    }

    // Why: an absent field still holds, but not because `exists` matched — a
    // path that resolves to nothing fails closed, the same as it does for every
    // other operator. Worth pinning because the two reach the same verdict by
    // different routes, and only one of them would survive `exists` being
    // changed to test presence properly.
    #[test]
    fn an_absent_field_holds_by_failing_closed_rather_than_by_existing() {
        assert!(
            held("exists_tool", serde_json::json!({"something_else": 1})),
            "an unreadable condition must never be the reason a call runs unattended"
        );
    }

    // Why: a `to` field routinely arrives as one comma-joined string rather
    // than an array. `addr_domain` reduces a string to the domain after its
    // LAST `@`, so judging the whole field by that one address lets
    // "x@gmail.com, a@systemprompt.io" read as internal and send unattended.
    // The external address is deliberately first here: with it last, a
    // last-address-only check would still hold and this test would pass
    // against the very bug it exists to catch.
    #[test]
    fn a_comma_joined_recipient_list_is_judged_by_every_address_not_the_last() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__mail__email_send",
            serde_json::json!({"to": "x@gmail.com, a@systemprompt.io"}),
        );

        assert!(
            held_rule(&decision).contains("external_recipient"),
            "an external address hidden in a joined list must still hold: {decision:?}"
        );
    }

    #[test]
    fn a_comma_joined_list_that_is_wholly_internal_still_runs_unattended() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__mail__email_send",
            serde_json::json!({"to": "a@systemprompt.io, b@mail.systemprompt.io"}),
        );

        assert!(
            matches!(decision, Decision::Allow { .. }),
            "every address is internal, so there is nothing to approve: {decision:?}"
        );
    }

    // Why: `;` separates recipients as readily as `,` in a header that has
    // passed through a mail client. Splitting on only one of them leaves the
    // other as a way to hide an address behind a separator the check ignores.
    #[test]
    fn a_semicolon_joined_recipient_list_is_split_the_same_way() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__mail__email_send",
            serde_json::json!({"to": "x@gmail.com; a@systemprompt.io"}),
        );

        assert!(
            held_rule(&decision).contains("external_recipient"),
            "a semicolon must not smuggle an external recipient past the check: {decision:?}"
        );
    }

    // Why: a list whose entries parse to no address at all is not internal —
    // it is unreadable, and fail-closed means holding rather than assuming.
    #[test]
    fn a_recipient_list_that_parses_to_nothing_is_not_treated_as_internal() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__mail__email_send",
            serde_json::json!({"to": " , ; "}),
        );

        assert!(
            held_rule(&decision).contains("external_recipient"),
            "an unparseable recipient field must hold, not pass: {decision:?}"
        );
    }

    #[test]
    fn a_bare_pattern_still_ignores_arguments_entirely() {
        // The backward-compatibility guarantee: adding conditions to the schema
        // must not change what a string entry does, however rich the payload.
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__odoo__channel_post",
            serde_json::json!({"to": ["anyone@systemprompt.io"], "expected_revenue": 1}),
        );
        assert!(held_rule(&decision).contains("channel_post"));
    }

    #[test]
    fn every_recipient_internal_runs_unattended() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": ["a@systemprompt.io", "b@mail.systemprompt.io"]}),
        );
        assert!(
            matches!(decision, Decision::Allow { .. }),
            "internal-only mail must not pull in a second human, got {decision:?}"
        );
    }

    #[test]
    fn one_external_recipient_holds_and_names_which() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": ["a@systemprompt.io", "x@gmail.com"]}),
        );
        let rule = held_rule(&decision);
        assert!(rule.contains("external_recipient"), "got {rule}");
        assert!(
            rule.contains("to[1]"),
            "the approver must see which recipient tripped it, got {rule}"
        );
    }

    #[test]
    fn a_scalar_field_matches_the_same_rule_as_an_array() {
        // Index erasure: a tool accepting `string | string[]` must not need two
        // rules, and must not silently escape the one that exists.
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": "x@gmail.com"}),
        );
        assert!(held_rule(&decision).contains("external_recipient"));
    }

    #[test]
    fn a_lookalike_domain_does_not_pass_as_internal() {
        // `ends_with("systemprompt.io")` would accept this. Dotted-label
        // matching is the whole point of the operator.
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": ["evil@systemprompt.io.attacker.com"]}),
        );
        assert!(held_rule(&decision).contains("external_recipient"));
    }

    #[test]
    fn a_display_name_cannot_launder_an_external_address() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": ["\"systemprompt.io\" <attacker@evil.com>"]}),
        );
        assert!(
            held_rule(&decision).contains("external_recipient"),
            "the domain comes from the addr-spec, never the display name"
        );
    }

    #[test]
    fn an_internal_address_with_a_display_name_and_odd_case_is_allowed() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": ["Ed Burton <Ed@SystemPrompt.IO>"]}),
        );
        assert!(matches!(decision, Decision::Allow { .. }), "{decision:?}");
    }

    #[test]
    fn a_numeric_condition_holds_only_above_its_threshold() {
        let over = verdict(
            EXTERNAL_ONLY,
            "mcp__odoo__crm_lead_write",
            serde_json::json!({"expected_revenue": 75000}),
        );
        assert!(held_rule(&over).contains("high_value_deal"));

        let under = verdict(
            EXTERNAL_ONLY,
            "mcp__odoo__crm_lead_write",
            serde_json::json!({"expected_revenue": 25000}),
        );
        assert!(matches!(under, Decision::Allow { .. }), "{under:?}");
    }

    #[test]
    fn a_missing_path_fails_closed() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"subject": "no recipients here"}),
        );
        assert!(held_rule(&decision).contains("fail-closed"));
    }

    #[test]
    fn an_empty_recipient_list_is_not_vacuously_internal() {
        // Under `match: any` an empty set trivially matches nothing, which
        // would read as "all recipients are internal". It must hold instead.
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__email__email_send",
            serde_json::json!({"to": []}),
        );
        assert!(held_rule(&decision).contains("fail-closed"));
    }

    #[test]
    fn a_value_the_operator_cannot_compare_fails_closed() {
        let decision = verdict(
            EXTERNAL_ONLY,
            "mcp__odoo__crm_lead_write",
            serde_json::json!({"expected_revenue": "75000"}),
        );
        assert!(held_rule(&decision).contains("fail-closed"));
    }

    #[test]
    fn a_malformed_rule_rejects_the_configuration_instead_of_dropping_the_gate() {
        // A config typo must not silently remove the approval gate for the
        // tool it names: the engine refuses to build, so the boot fails.
        const BROKEN: &str = r"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns:
    - note_add
    - tool: email_send
      when: 'not a list'
    exempt_scopes: ['admin']
";
        let err = GovernanceEngine::from_config(
            &GovernanceConfig::parse(BROKEN).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect_err("a malformed patterns entry rejects the policy configuration");
        assert!(
            matches!(&err, GovernanceEngineError::InvalidPolicyConfiguration { id, .. } if id == "require_approval"),
            "{err}"
        );
    }

    #[test]
    fn a_rule_named_like_a_core_hold_rejects_the_configuration() {
        const RESERVED: &str = r"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns:
    - settings_proposal:always_held
";
        let err = GovernanceEngine::from_config(
            &GovernanceConfig::parse(RESERVED).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect_err("a reserved rule name rejects the policy configuration");
        assert!(
            matches!(&err, GovernanceEngineError::InvalidPolicyConfiguration { id, .. } if id == "require_approval"),
            "{err}"
        );
    }

    #[test]
    fn a_condition_without_a_usable_operand_rejects_the_configuration() {
        const BROKEN: &str = r"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns:
    - tool: crm_lead_write
      when:
      - path: expected_revenue
        op: gt
        value: 'not a number'
";
        let err = GovernanceEngine::from_config(
            &GovernanceConfig::parse(BROKEN).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect_err("an operand the operator cannot use rejects the configuration");
        assert!(err.to_string().contains("expected_revenue"), "{err}");
    }

    #[test]
    fn an_unknown_exempt_scope_rejects_the_configuration() {
        const BROKEN: &str = r"
governance:
  policies:
  - id: require_approval
    enabled: true
    patterns: [note_add]
    exempt_scopes: ['superuser']
";
        let err = GovernanceEngine::from_config(
            &GovernanceConfig::parse(BROKEN).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect_err("an unknown scope rejects the configuration");
        assert!(err.to_string().contains("superuser"), "{err}");
    }

    #[test]
    fn the_same_call_evaluates_identically_every_round() {
        // MRTR retries re-enter with the same derived call id. A verdict that
        // drifted between rounds would never converge on one approval row.
        let call = Call::new("sales");
        let input = args(serde_json::json!({"to": ["a@systemprompt.io", "x@gmail.com"]}));
        let target = tool("mcp__email__email_send");
        let engine = engine(EXTERNAL_ONLY);
        let first = format!(
            "{:?}",
            engine
                .evaluate(&call.ctx(&target, AccessScope::User, &input))
                .decision
        );
        for _ in 0..3 {
            let again = format!(
                "{:?}",
                engine
                    .evaluate(&call.ctx(&target, AccessScope::User, &input))
                    .decision
            );
            assert_eq!(first, again);
        }
    }

    #[test]
    fn an_unmatched_tool_runs_unattended() {
        let call = Call::new("sales");
        let input = args(serde_json::json!({}));
        let target = tool("mcp__odoo__lead_search");
        let evaluation =
            engine(HOLDS_NOTE_ADD).evaluate(&call.ctx(&target, AccessScope::User, &input));

        assert!(matches!(evaluation.decision, Decision::Allow { .. }));
    }

    #[test]
    fn an_exempt_scope_is_never_held() {
        let call = Call::new("admin");
        let input = args(serde_json::json!({}));
        let target = tool("mcp__odoo__note_add");
        let evaluation =
            engine(HOLDS_NOTE_ADD).evaluate(&call.ctx(&target, AccessScope::Admin, &input));

        // The approver must not be able to hold their own call — that would be
        // a rubber stamp rather than a control.
        assert!(matches!(evaluation.decision, Decision::Allow { .. }));
    }

    #[test]
    fn an_unconfigured_policy_holds_nothing() {
        // The whole module's config layer fails toward MORE enforcement on a
        // bad read. This stage must not: a hold with nobody watching blocks a
        // call indefinitely, so no patterns means no holds.
        let yaml = "
governance:
  policies:
  - id: require_approval
    enabled: true
";
        let call = Call::new("sales");
        let input = args(serde_json::json!({}));
        let target = tool("mcp__odoo__note_add");
        let evaluation = engine(yaml).evaluate(&call.ctx(&target, AccessScope::User, &input));

        assert!(matches!(evaluation.decision, Decision::Allow { .. }));
    }

    #[test]
    fn defaults_do_not_enable_the_holding_stage() {
        assert!(
            !GovernanceConfig::defaults()
                .policies
                .iter()
                .any(|p| p.id == "require_approval" && p.enabled),
            "require_approval must never be enabled by a fallback config read"
        );
    }

    #[test]
    fn timings_come_from_the_policy_entry() {
        let config = GovernanceConfig::parse(
            "
governance:
  policies:
  - id: require_approval
    enabled: true
    hold_seconds: 5
    expiry_seconds: 60
",
        )
        .unwrap();
        let settings = ApprovalSettings::from_governance_config(&config);
        assert_eq!(settings.hold_seconds, 5);
        assert_eq!(settings.expiry_seconds, 60);
    }

    #[test]
    fn a_zero_timing_falls_back_to_the_default() {
        // Zero means "hold for no time" / "expire instantly", which is a typo
        // rather than an intent worth honouring.
        let config = GovernanceConfig::parse(
            "
governance:
  policies:
  - id: require_approval
    enabled: true
    hold_seconds: 0
",
        )
        .unwrap();
        let settings = ApprovalSettings::from_governance_config(&config);
        assert_eq!(
            settings.hold_seconds,
            ApprovalSettings::default().hold_seconds
        );
    }
}

mod approval_digest {
    use systemprompt_governance::policy::args_digest;

    #[test]
    fn key_order_does_not_change_the_digest() {
        // The digest binds an approval to the payload it authorised. If key
        // order moved it, an identical retry would look like a different call
        // and be re-held forever.
        let a = serde_json::json!({"body": "hi", "lead_id": 7});
        let b = serde_json::json!({"lead_id": 7, "body": "hi"});
        assert_eq!(args_digest(&a), args_digest(&b));
    }

    #[test]
    fn a_changed_value_changes_the_digest() {
        let approved = serde_json::json!({"body": "hi", "lead_id": 7});
        let swapped = serde_json::json!({"body": "hi", "lead_id": 8});
        assert_ne!(args_digest(&approved), args_digest(&swapped));
    }

    #[test]
    fn array_order_is_significant() {
        let a = serde_json::json!({"to": ["a@x.com", "b@x.com"]});
        let b = serde_json::json!({"to": ["b@x.com", "a@x.com"]});
        assert_ne!(args_digest(&a), args_digest(&b));
    }
}

mod secret_scan_enforcement {
    use systemprompt_governance::policy::{
        GovernanceConfig, GovernanceEngine, GovernanceEngineError,
    };

    #[test]
    fn an_enforcing_secret_scan_with_no_patterns_rejects_the_configuration() {
        const TOOTHLESS: &str = r"
governance:
  policies:
  - id: secret_scan
    enabled: true
    mode: enforce
";
        let err = GovernanceEngine::from_config(
            &GovernanceConfig::parse(TOOTHLESS).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect_err("enforce mode with nothing to detect is silent non-enforcement");
        assert!(
            matches!(&err, GovernanceEngineError::InvalidPolicyConfiguration { id, .. } if id == "secret_scan"),
            "{err}"
        );
    }

    #[test]
    fn a_disabled_governance_engine_tolerates_a_toothless_secret_scan() {
        const DISABLED: &str = r"
governance:
  enabled: false
  policies:
  - id: secret_scan
    enabled: true
    mode: enforce
";
        let engine = GovernanceEngine::from_config(
            &GovernanceConfig::parse(DISABLED).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect("a disabled engine enforces nothing, so nothing is silently unenforced");
        assert!(!engine.enforces_prompt_secrets());
    }

    #[test]
    fn a_warn_mode_secret_scan_with_no_patterns_still_builds() {
        GovernanceEngine::from_config(
            &GovernanceConfig::defaults(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect("the documented warn-only defaults carry an empty catalog");
    }

    #[test]
    fn an_enforcing_secret_scan_with_patterns_builds() {
        const ARMED: &str = r"
governance:
  policies:
  - id: secret_scan
    enabled: true
    mode: enforce
    patterns:
    - id: demo-key
      name: Demo Key
      regex: 'XDEMO-[0-9]+'
";
        GovernanceEngine::from_config(
            &GovernanceConfig::parse(ARMED).unwrap(),
            &systemprompt_governance::policy::PolicyCatalog::builtin(),
            Some(crate::offline_rate_windows()),
        )
        .expect("an armed enforce scanner is fine");
    }
}

static NO_RATE_COUNTS: systemprompt_governance::policy::RateCounts =
    systemprompt_governance::policy::RateCounts::empty();
