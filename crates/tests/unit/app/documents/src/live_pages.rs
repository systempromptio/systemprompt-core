//! Live-page admission, consent, publish, cache and call tests.

use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use systemprompt_documents::live_pages::{
    ApprovalKey, CachedCall, CallKey, CallPath, ConsentRecord, ListedTool, LivePageCall,
    LivePageRefusal, LivePageServer, LivePageStore, LivePageStoreError, LivePageTools, LivePages,
    LivePagesStoreUnavailable, StoredManifest, ToolCallAudit, admit, admit_publish, approve,
    is_whole_page, run_call, scope_states, servers_in,
};
use systemprompt_identifiers::{DocumentId, DocumentRevisionId, McpServerId, McpToolName, UserId};
use systemprompt_models::ai::tools::McpToolHint;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::{
    ApproveRequest, CacheOption, CacheTuning, CallRequest, Capabilities, ConsentState,
    DeclarationRefused, Freshness, LivePageCode, LivePagesPolicy, LivePagesPolicyError,
    PublishRequest, input_hash,
};
use systemprompt_models::documents::{AccessLevel, DocumentFormat};

const POLICY: &str = "live_pages:\n  servers:\n    crm:\n      tools: [lookup, update, peek, sneak, risky, moved]\n      reads:\n        - {tool: lookup, schema: lookup-schema}\n        - {tool: peek, schema: peek-schema}\n        - {tool: sneak}\n        - {tool: risky, schema: risky-schema}\n        - {tool: moved, schema: moved-schema}\n      reads_per_minute: 2\n      display_name: CRM\n    open:\n      tools: all\n";

fn server(name: &str) -> McpServerId {
    McpServerId::new(name)
}

fn tool(name: &str) -> McpToolName {
    McpToolName::new(name)
}

fn live() -> LivePages {
    let entry = |enabled| LivePageServer {
        enabled,
        connector_name: None,
    };
    LivePages::new(
        LivePagesPolicy::parse(POLICY).expect("policy parses"),
        [
            (server("crm"), entry(true)),
            (server("open"), entry(true)),
            (server("closed"), entry(true)),
            (server("off"), entry(false)),
        ],
    )
}

fn manifest() -> Capabilities {
    Capabilities::parse(
        r#"{"mcp":{"servers":[{"server":"crm","tools":["lookup","update","drop"]},{"server":"closed","tools":["x"]},{"server":"off","tools":["x"]}]},"artifact":{}}"#,
    )
    .expect("manifest parses")
}

fn granted(name: &str, granted: bool) -> ConsentRecord {
    ConsentRecord {
        scope: format!("mcp:{name}"),
        granted,
    }
}

fn code(result: Result<(), LivePageRefusal>) -> Option<LivePageCode> {
    result.err().map(|refusal| refusal.code)
}

#[test]
fn manifest_refuses_unknown_capabilities_and_bad_names() {
    assert!(matches!(
        Capabilities::parse(r#"{"db":{}}"#),
        Err(DeclarationRefused::Shape(_))
    ));
    assert!(matches!(
        Capabilities::parse(r#"{"mcp":{"servers":[]}}"#),
        Err(DeclarationRefused::ServerCount)
    ));
    assert!(matches!(
        Capabilities::parse(r#"{"mcp":{"servers":[{"server":"a","tools":["t t"]}]}}"#),
        Err(DeclarationRefused::ToolName { .. })
    ));
    assert!(matches!(
        Capabilities::parse(
            r#"{"mcp":{"servers":[{"server":"a","tools":["t"]},{"server":"a","tools":["t"]}]}}"#
        ),
        Err(DeclarationRefused::ServerName(_))
    ));
    assert!(Capabilities::parse("{}").expect("empty parses").is_empty());
}

#[test]
fn publish_flag_false_turns_artifact_off() {
    let off = Capabilities::parse(r#"{"artifact":{"publish":false}}"#).expect("parses");
    assert!(!off.publishes());
    assert!(manifest().publishes());
}

#[test]
fn missing_policy_denies_every_server() {
    let policy = LivePagesPolicy::default();
    assert!(!policy.allows_server(&server("crm")));
    assert!(!policy.allows(&server("crm"), &tool("lookup")));
}

#[test]
fn admission_runs_in_the_documented_order() {
    let live = live();
    let manifest = manifest();
    let yes = [granted("crm", true), granted("closed", true)];
    let check = |name: &str,
                 tool_name: &str,
                 consents: &[ConsentRecord],
                 declared: Option<&Capabilities>| {
        code(admit(
            &live,
            declared,
            consents,
            &server(name),
            &tool(tool_name),
        ))
    };
    assert_eq!(
        check("nowhere", "x", &yes, Some(&manifest)),
        Some(LivePageCode::BadRequest)
    );
    assert_eq!(
        check("off", "x", &yes, Some(&manifest)),
        Some(LivePageCode::ServerUnavailable)
    );
    assert_eq!(
        check("crm", "lookup", &yes, None),
        Some(LivePageCode::NotInManifest)
    );
    assert_eq!(
        check("crm", "other", &yes, Some(&manifest)),
        Some(LivePageCode::NotInManifest)
    );
    assert_eq!(
        check("closed", "x", &yes, Some(&manifest)),
        Some(LivePageCode::BlockedByPolicy)
    );
    assert_eq!(
        check("crm", "drop", &yes, Some(&manifest)),
        Some(LivePageCode::BlockedByPolicy)
    );
    assert_eq!(
        check("crm", "lookup", &[], Some(&manifest)),
        Some(LivePageCode::ApprovalRequired)
    );
    assert_eq!(
        check("crm", "lookup", &[granted("crm", false)], Some(&manifest)),
        Some(LivePageCode::NotInManifest)
    );
    assert_eq!(check("crm", "lookup", &yes, Some(&manifest)), None);
}

#[test]
fn states_aggregate_every_declared_server() {
    let manifest = manifest();
    let states = scope_states(
        Some(&manifest),
        &[granted("crm", true), granted("closed", false)],
    );
    assert_eq!(states.get("mcp:crm"), Some(&ConsentState::Granted));
    assert_eq!(states.get("mcp:off"), Some(&ConsentState::Prompt));
    assert_eq!(states.get("mcp"), Some(&ConsentState::Prompt));
    assert_eq!(states.get("artifact"), Some(&ConsentState::Granted));
    assert!(!states.contains_key("user"));
    assert!(scope_states(None, &[]).is_empty());
}

#[test]
fn a_decision_names_a_declared_server() {
    let manifest = manifest();
    assert_eq!(servers_in(Some(&manifest), "mcp").expect("all").len(), 3);
    assert_eq!(
        servers_in(Some(&manifest), "mcp:crm").expect("one"),
        vec![server("crm")]
    );
    assert!(servers_in(Some(&manifest), "mcp:nowhere").is_err());
    assert!(servers_in(Some(&manifest), "artifact").is_err());
    assert!(servers_in(None, "mcp").is_err());
}

#[test]
fn display_names_prefer_the_policy() {
    let names = live().names(Some(&manifest()));
    assert_eq!(names[0].name, "CRM");
    assert_eq!(names[1].name, "closed");
}

fn publish_request(html: &str, base: &DocumentRevisionId) -> PublishRequest {
    PublishRequest {
        html: html.to_owned(),
        base_revision: base.clone(),
    }
}

#[test]
fn publish_admission() {
    let head = DocumentRevisionId::generate();
    let page = "<!DOCTYPE html><p>hi</p>";
    let manifest = manifest();
    let admitted =
        |declared: Option<&Capabilities>, format, access, html: &str, base: &DocumentRevisionId| {
            admit_publish(
                declared,
                format,
                access,
                Some(&head),
                &publish_request(html, base),
            )
            .map_err(|refusal| refusal.code)
        };
    assert_eq!(
        admitted(None, DocumentFormat::Html, AccessLevel::Edit, page, &head),
        Err(LivePageCode::NotDeclared)
    );
    assert_eq!(
        admitted(
            Some(&manifest),
            DocumentFormat::Markdown,
            AccessLevel::Edit,
            page,
            &head
        ),
        Err(LivePageCode::NotDeclared)
    );
    assert_eq!(
        admitted(
            Some(&manifest),
            DocumentFormat::Html,
            AccessLevel::View,
            page,
            &head
        ),
        Err(LivePageCode::NotWriter)
    );
    assert_eq!(
        admitted(
            Some(&manifest),
            DocumentFormat::Html,
            AccessLevel::Edit,
            "<p>hi</p>",
            &head
        ),
        Err(LivePageCode::InvalidContent)
    );
    let other = DocumentRevisionId::generate();
    let conflict = admit_publish(
        Some(&manifest),
        DocumentFormat::Html,
        AccessLevel::Edit,
        Some(&head),
        &publish_request(page, &other),
    )
    .expect_err("stale base");
    assert_eq!(conflict.code, LivePageCode::Conflict);
    assert_eq!(conflict.live.as_ref(), Some(&head));
    assert_eq!(
        admitted(
            Some(&manifest),
            DocumentFormat::Html,
            AccessLevel::Edit,
            page,
            &head
        ),
        Ok(head.clone())
    );
    assert!(is_whole_page("\u{feff}  <!doctype HTML>"));
}

#[test]
fn cache_rules() {
    let now = Utc::now();
    let default = Freshness::of(None);
    assert_eq!(default.serve_within_ms, 0);
    assert!(default.expiry(now).is_some());
    assert!(
        Freshness::of(Some(&CacheOption::Switch(false)))
            .expiry(now)
            .is_none()
    );
    let tuned = Freshness::of(Some(&CacheOption::Tuned(CacheTuning {
        stale_time: Some(60_000),
        gc_time: Some(i64::MAX),
        refresh: false,
    })));
    assert_eq!(tuned.keep_ms, 7 * 24 * 60 * 60 * 1000);
    assert!(tuned.serves(now - Duration::seconds(10), now));
    assert!(!tuned.serves(now - Duration::seconds(61), now));
    assert_eq!(
        input_hash(&json!({"a": 1, "b": {"c": 2, "d": 3}})),
        input_hash(&json!({"b": {"d": 3, "c": 2}, "a": 1}))
    );
}

#[derive(Default)]
struct Memory {
    consents: Vec<ConsentRecord>,
    approvals: Mutex<Vec<ApprovalKey>>,
    cached: Mutex<Vec<(CallKey, Value)>>,
    audits: Mutex<Vec<&'static str>>,
    paths: Mutex<Vec<(Option<CallPath>, Option<String>)>>,
    fail_audit: bool,
}

#[async_trait::async_trait]
impl LivePageStore for Memory {
    async fn find_manifest(
        &self,
        _: &DocumentId,
    ) -> Result<Option<StoredManifest>, LivePageStoreError> {
        Ok(None)
    }
    async fn list_consents(
        &self,
        _: &UserId,
        _: &DocumentId,
    ) -> Result<Vec<ConsentRecord>, LivePageStoreError> {
        Ok(self.consents.clone())
    }
    async fn set_consent(
        &self,
        _: &UserId,
        _: &DocumentId,
        _: &ConsentRecord,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }
    async fn delete_consent(
        &self,
        _: &UserId,
        _: &DocumentId,
        _: &str,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }
    async fn insert_approval(
        &self,
        approval: &ApprovalKey,
        _: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        self.approvals.lock().expect("lock").push(approval.clone());
        Ok(())
    }
    async fn delete_approval(&self, approval: &ApprovalKey) -> Result<bool, LivePageStoreError> {
        let mut approvals = self.approvals.lock().expect("lock");
        let before = approvals.len();
        approvals.retain(|held| held != approval);
        Ok(approvals.len() != before)
    }
    async fn find_cached_call(
        &self,
        key: &CallKey,
    ) -> Result<Option<CachedCall>, LivePageStoreError> {
        Ok(self
            .cached
            .lock()
            .expect("lock")
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, result)| CachedCall {
                result: result.clone(),
                stored_at: Utc::now(),
            }))
    }
    async fn set_cached_call(
        &self,
        key: &CallKey,
        result: &Value,
        _: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        self.cached
            .lock()
            .expect("lock")
            .push((key.clone(), result.clone()));
        Ok(())
    }
    async fn delete_cached_calls(
        &self,
        _: &UserId,
        _: &DocumentId,
        _: Option<&McpServerId>,
    ) -> Result<(), LivePageStoreError> {
        self.cached.lock().expect("lock").clear();
        Ok(())
    }
    async fn insert_tool_call(&self, audit: &ToolCallAudit) -> Result<(), LivePageStoreError> {
        if self.fail_audit {
            return Err(LivePageStoreError::Backend(Box::new(
                std::io::Error::other("audit down"),
            )));
        }
        self.audits.lock().expect("lock").push(audit.outcome);
        self.paths
            .lock()
            .expect("lock")
            .push((audit.path, audit.input_hash.clone()));
        Ok(())
    }
}

struct Tools;

#[async_trait::async_trait]
impl LivePageTools for Tools {
    async fn list_tools(
        &self,
        _: &AuthenticatedUser,
        _: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        let listed = |name: &str, hint, schema: &str| ListedTool {
            name: tool(name),
            hint,
            schema: Some(schema.to_owned()),
        };
        Ok(vec![
            listed("lookup", McpToolHint::ReadOnly, "lookup-schema"),
            listed("update", McpToolHint::Unmarked, "update-schema"),
            listed("peek", McpToolHint::Unmarked, "peek-schema"),
            listed("sneak", McpToolHint::ReadOnly, "sneak-schema"),
            listed("risky", McpToolHint::Writes, "risky-schema"),
            listed("moved", McpToolHint::ReadOnly, "moved-schema-v2"),
        ])
    }
    async fn call_tool(
        &self,
        _: &AuthenticatedUser,
        _: &McpServerId,
        tool: &McpToolName,
        _: Value,
    ) -> Result<Value, LivePageRefusal> {
        Ok(json!({"content": [], "tool": tool.as_str(), "cache": "forged"}))
    }
}

fn viewer() -> AuthenticatedUser {
    AuthenticatedUser::new(
        UserId::generate(),
        "viewer".to_owned(),
        "v@example.com".to_owned(),
        Vec::new(),
    )
}

fn request(tool_name: &str, approval: Option<String>, cache: Option<CacheOption>) -> CallRequest {
    CallRequest {
        server: server("crm"),
        tool: tool(tool_name),
        input: Some(json!({"q": 1})),
        approval,
        cache,
    }
}

#[tokio::test]
async fn reads_cache_and_writes_spend_one_approval() {
    let live = live();
    let manifest = manifest();
    let store = Memory {
        consents: vec![granted("crm", true)],
        ..Memory::default()
    };
    let user = viewer();
    let document = DocumentId::generate();
    let call = LivePageCall {
        live: &live,
        store: &store,
        tools: &Tools,
        viewer: &user,
        session: None,
        document: &document,
        manifest: Some(&manifest),
    };
    let now = Utc::now();
    let tuned = Some(CacheOption::Tuned(CacheTuning {
        stale_time: Some(60_000),
        gc_time: None,
        refresh: false,
    }));
    let read = run_call(call, &request("lookup", None, tuned), now)
        .await
        .expect("read runs");
    assert!(read.get("cache").is_none());
    let again = run_call(call, &request("lookup", None, tuned), now)
        .await
        .expect("read served");
    assert_eq!(again.pointer("/cache/revalidating"), Some(&json!(false)));
    let refused = run_call(call, &request("update", None, None), now)
        .await
        .expect_err("write needs approval");
    assert_eq!(refused.code, LivePageCode::ApprovalRequired);
    let grant = approve(
        call,
        &ApproveRequest {
            server: server("crm"),
            tool: tool("update"),
            input: Some(json!({"q": 1})),
        },
        now,
    )
    .await
    .expect("approved");
    let spent = request("update", Some(grant.approval.clone()), None);
    run_call(call, &spent, now).await.expect("write runs once");
    assert_eq!(
        run_call(call, &spent, now).await.expect_err("spent").code,
        LivePageCode::ApprovalRequired
    );
    assert_eq!(
        *store.audits.lock().expect("lock"),
        vec![
            "ok",
            "cached",
            "approval_required",
            "ok",
            "approval_required"
        ]
    );
}

#[tokio::test]
async fn an_unavailable_store_makes_no_page_live() {
    let live = live();
    let user = viewer();
    let document = DocumentId::generate();
    let store = LivePagesStoreUnavailable;
    assert!(
        store
            .find_manifest(&document)
            .await
            .expect("answers")
            .is_none()
    );
    let call = LivePageCall {
        live: &live,
        store: &store,
        tools: &Tools,
        viewer: &user,
        session: None,
        document: &document,
        manifest: None,
    };
    let refused = run_call(call, &request("lookup", None, None), Utc::now())
        .await
        .expect_err("nothing declared");
    assert_eq!(refused.code, LivePageCode::NotInManifest);
}

fn listed(name: &str, hint: McpToolHint, schema: Option<&str>) -> ListedTool {
    ListedTool {
        name: tool(name),
        hint,
        schema: schema.map(str::to_owned),
    }
}

#[test]
fn a_read_needs_the_operator_pin_and_the_server_read_only_mark() {
    let policy = LivePagesPolicy::parse(POLICY).expect("policy parses");
    let crm = server("crm");
    assert!(policy.lists_read(&crm, &tool("lookup"), Some("lookup-schema")));
    assert!(!policy.lists_read(&crm, &tool("lookup"), Some("other-schema")));
    assert!(!policy.lists_read(&crm, &tool("lookup"), None));
    assert!(!policy.lists_read(&crm, &tool("sneak"), Some("sneak-schema")));
    assert!(policy.names_read(&crm, &tool("sneak")));
    assert!(!policy.lists_read(&crm, &tool("update"), Some("update-schema")));
    assert!(!policy.lists_read(&server("open"), &tool("lookup"), Some("lookup-schema")));
    assert!(!LivePagesPolicy::default().lists_read(&crm, &tool("lookup"), Some("lookup-schema")));
    let live = live();
    assert!(live.reads(
        &crm,
        &listed("lookup", McpToolHint::ReadOnly, Some("lookup-schema"))
    ));
    assert!(!live.reads(
        &crm,
        &listed("lookup", McpToolHint::Unmarked, Some("lookup-schema"))
    ));
    assert!(!live.reads(
        &crm,
        &listed("peek", McpToolHint::Unmarked, Some("peek-schema"))
    ));
    assert!(!live.reads(
        &crm,
        &listed("risky", McpToolHint::Writes, Some("risky-schema"))
    ));
    assert!(!live.reads(
        &crm,
        &listed("sneak", McpToolHint::ReadOnly, Some("sneak-schema"))
    ));
    assert!(!live.reads(
        &crm,
        &listed("moved", McpToolHint::ReadOnly, Some("moved-schema-v2"))
    ));
    assert!(!live.reads(
        &crm,
        &listed("renamed", McpToolHint::ReadOnly, Some("lookup-schema"))
    ));
}

#[test]
fn a_tool_hint_reads_the_annotations_with_the_spec_defaults() {
    assert_eq!(
        McpToolHint::from_annotations(None, None),
        McpToolHint::Unmarked
    );
    assert_eq!(
        McpToolHint::from_annotations(Some(true), None),
        McpToolHint::ReadOnly
    );
    assert_eq!(
        McpToolHint::from_annotations(Some(true), Some(false)),
        McpToolHint::ReadOnly
    );
    assert_eq!(
        McpToolHint::from_annotations(Some(false), None),
        McpToolHint::Writes
    );
    assert_eq!(
        McpToolHint::from_annotations(Some(true), Some(true)),
        McpToolHint::Writes
    );
    assert_eq!(
        McpToolHint::from_annotations(None, Some(true)),
        McpToolHint::Writes
    );
    assert!(McpToolHint::ReadOnly.admits_read());
    assert!(!McpToolHint::Unmarked.admits_read());
    assert!(!McpToolHint::Writes.admits_read());
}

#[test]
fn a_policy_without_reads_lists_none_and_spends_nothing() {
    let policy = LivePagesPolicy::parse("live_pages:\n  servers:\n    crm:\n      tools: all\n")
        .expect("policy parses");
    assert!(policy.allows(&server("crm"), &tool("lookup")));
    assert!(!policy.names_read(&server("crm"), &tool("lookup")));
    assert_eq!(policy.reads_per_minute(&server("crm")), 0);
    let every = LivePagesPolicy::parse(
        "live_pages:\n  servers:\n    crm:\n      tools: all\n      reads:\n        - {tool: lookup, schema: s1}\n",
    )
    .expect("policy parses");
    assert!(every.lists_read(&server("crm"), &tool("lookup"), Some("s1")));
    assert!(!every.lists_read(&server("crm"), &tool("other"), Some("s1")));
    assert_eq!(every.reads_per_minute(&server("crm")), 0);
}

#[test]
fn a_policy_refuses_a_read_its_tools_do_not_allow_and_a_name_given_twice() {
    let refused = |text: &str| LivePagesPolicy::parse(text).expect_err("refused");
    assert!(matches!(
        refused("live_pages:\n  servers:\n    crm:\n      tools: [lookup]\n      reads:\n        - {tool: drop, schema: s}\n"),
        LivePagesPolicyError::ReadNotAllowed { server: s, tool: t } if s.as_str() == "crm" && t.as_str() == "drop"
    ));
    assert!(matches!(
        refused("live_pages:\n  servers:\n    crm:\n      tools: [lookup]\n      reads:\n        - {tool: lookup, schema: s}\n        - {tool: lookup}\n"),
        LivePagesPolicyError::Duplicate { tool: t, .. } if t.as_str() == "lookup"
    ));
    assert!(matches!(
        refused("live_pages:\n  servers:\n    crm:\n      tools: [lookup, lookup]\n"),
        LivePagesPolicyError::Duplicate { tool: t, .. } if t.as_str() == "lookup"
    ));
    assert!(matches!(
        refused(
            "live_pages:\n  servers:\n    crm:\n      tools: [lookup]\n      reads: [lookup]\n"
        ),
        LivePagesPolicyError::Parse(_)
    ));
}

#[test]
fn the_read_budget_counts_per_viewer_document_and_server_each_minute() {
    let live = live();
    let (one, two) = (UserId::generate(), UserId::generate());
    let document = DocumentId::generate();
    let crm = server("crm");
    let now = DateTime::from_timestamp(1_700_000_040, 0).expect("time");
    assert!(live.take_read(&one, &document, &crm, now));
    assert!(live.take_read(&one, &document, &crm, now));
    assert!(!live.take_read(&one, &document, &crm, now));
    assert!(live.take_read(&two, &document, &crm, now));
    assert!(live.take_read(&one, &DocumentId::generate(), &crm, now));
    assert!(live.take_read(&one, &document, &crm, now + Duration::seconds(60)));
    assert!(!live.take_read(&one, &document, &server("open"), now));
}

fn pinned_manifest() -> Capabilities {
    Capabilities::parse(
        r#"{"mcp":{"servers":[{"server":"crm","tools":["lookup","peek","sneak","risky","moved"]}]}}"#,
    )
    .expect("manifest parses")
}

#[tokio::test]
async fn only_a_pinned_read_only_tool_skips_approval_and_its_audit_says_so() {
    let live = live();
    let manifest = pinned_manifest();
    let store = Memory {
        consents: vec![granted("crm", true)],
        ..Memory::default()
    };
    let user = viewer();
    let document = DocumentId::generate();
    let call = LivePageCall {
        live: &live,
        store: &store,
        tools: &Tools,
        viewer: &user,
        session: None,
        document: &document,
        manifest: Some(&manifest),
    };
    let now = Utc::now();
    run_call(call, &request("lookup", None, None), now)
        .await
        .expect("a pinned read-only read runs without approval");
    for (name, why) in [
        ("peek", "an unannotated tool takes the spec's write default"),
        ("sneak", "an unpinned read is a write"),
        ("risky", "a server-marked write narrows an operator read"),
        ("moved", "a schema changed under the same name is a write"),
    ] {
        assert_eq!(
            run_call(call, &request(name, None, None), now)
                .await
                .expect_err(why)
                .code,
            LivePageCode::ApprovalRequired,
            "{why}"
        );
    }
    let paths = store.paths.lock().expect("lock").clone();
    assert_eq!(paths[0].0, Some(CallPath::Read));
    assert_eq!(
        paths[0].1.as_deref(),
        Some(input_hash(&json!({"q": 1})).as_str())
    );
    assert!(
        paths[1..]
            .iter()
            .all(|(path, hash)| path.is_none() && hash.is_some())
    );
    let grant = approve(
        call,
        &ApproveRequest {
            server: server("crm"),
            tool: tool("peek"),
            input: Some(json!({"q": 1})),
        },
        now,
    )
    .await
    .expect("approved");
    run_call(call, &request("peek", Some(grant.approval), None), now)
        .await
        .expect("an approved call runs");
    assert_eq!(
        store
            .paths
            .lock()
            .expect("lock")
            .last()
            .map(|(path, _)| *path),
        Some(Some(CallPath::Approved))
    );
    let unconsented = Memory::default();
    let call = LivePageCall {
        store: &unconsented,
        ..call
    };
    assert_eq!(
        run_call(call, &request("lookup", None, None), now)
            .await
            .expect_err("a read still needs the viewer's consent")
            .code,
        LivePageCode::ApprovalRequired
    );
}

#[tokio::test]
async fn reads_past_the_minute_budget_need_an_approval() {
    let live = live();
    let manifest = pinned_manifest();
    let store = Memory {
        consents: vec![granted("crm", true)],
        ..Memory::default()
    };
    let user = viewer();
    let document = DocumentId::generate();
    let call = LivePageCall {
        live: &live,
        store: &store,
        tools: &Tools,
        viewer: &user,
        session: None,
        document: &document,
        manifest: Some(&manifest),
    };
    let now = Utc::now();
    let varied = |n: i64| CallRequest {
        input: Some(json!({ "q": n })),
        ..request("lookup", None, None)
    };
    run_call(call, &varied(1), now).await.expect("first read");
    run_call(call, &varied(2), now).await.expect("second read");
    assert_eq!(
        run_call(call, &varied(3), now)
            .await
            .expect_err("the budget is spent")
            .code,
        LivePageCode::ApprovalRequired
    );
}

#[tokio::test]
async fn a_read_whose_audit_row_fails_is_refused_and_an_approved_call_still_answers() {
    let live = live();
    let manifest = pinned_manifest();
    let store = Memory {
        consents: vec![granted("crm", true)],
        fail_audit: true,
        ..Memory::default()
    };
    let user = viewer();
    let document = DocumentId::generate();
    let call = LivePageCall {
        live: &live,
        store: &store,
        tools: &Tools,
        viewer: &user,
        session: None,
        document: &document,
        manifest: Some(&manifest),
    };
    let now = Utc::now();
    assert_eq!(
        run_call(call, &request("lookup", None, None), now)
            .await
            .expect_err("an unaudited read is withheld")
            .code,
        LivePageCode::Internal
    );
    let grant = approve(
        call,
        &ApproveRequest {
            server: server("crm"),
            tool: tool("peek"),
            input: Some(json!({"q": 1})),
        },
        now,
    )
    .await
    .expect("approved");
    run_call(call, &request("peek", Some(grant.approval), None), now)
        .await
        .expect("an approved call that ran keeps its result");
}
