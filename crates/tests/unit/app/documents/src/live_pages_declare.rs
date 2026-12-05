//! Declaring a live page's manifest, and the tool seam's session-carrying
//! calls.

use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use systemprompt_documents::live_pages::{
    ApprovalKey, CachedCall, CallKey, ConsentRecord, Declaration, Declared, DeclaredPage,
    ListedTool, LivePageActor, LivePageRefusal, LivePageServer, LivePageStore, LivePageStoreError,
    LivePageTools, LivePageToolsUnavailable, LivePages, LivePagesStoreUnavailable, StoredManifest,
    ToolCallAudit, declare,
};
use systemprompt_identifiers::{
    AgentName, ContextId, DocumentId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::ai::tools::McpToolHint;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::{
    CONTRACT_VERSION, Capabilities, LivePageCode, LivePagesPolicy,
};
use systemprompt_models::documents::{AccessLevel, DocumentFormat};

const POLICY: &str = "live_pages:\n  servers:\n    crm:\n      tools: [lookup, update]\n";

fn live() -> LivePages {
    let entry = |enabled| LivePageServer {
        enabled,
        connector_name: None,
    };
    LivePages::new(
        LivePagesPolicy::parse(POLICY).expect("policy parses"),
        [
            (McpServerId::new("crm"), entry(true)),
            (McpServerId::new("other"), entry(true)),
        ],
    )
}

#[derive(Default)]
struct Manifests {
    written: Mutex<Vec<(StoredManifest, UserId)>>,
    cleared: Mutex<usize>,
}

#[async_trait::async_trait]
impl LivePageStore for Manifests {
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
        Ok(Vec::new())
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
        _: &ApprovalKey,
        _: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }
    async fn delete_approval(&self, _: &ApprovalKey) -> Result<bool, LivePageStoreError> {
        Ok(false)
    }
    async fn find_cached_call(
        &self,
        _: &CallKey,
    ) -> Result<Option<CachedCall>, LivePageStoreError> {
        Ok(None)
    }
    async fn set_cached_call(
        &self,
        _: &CallKey,
        _: &Value,
        _: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }
    async fn delete_cached_calls(
        &self,
        _: &UserId,
        _: &DocumentId,
        _: Option<&McpServerId>,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }
    async fn insert_tool_call(&self, _: &ToolCallAudit) -> Result<(), LivePageStoreError> {
        Ok(())
    }
    async fn set_manifest(
        &self,
        _: &DocumentId,
        manifest: &StoredManifest,
        by: &UserId,
    ) -> Result<(), LivePageStoreError> {
        self.written
            .lock()
            .expect("written")
            .push((manifest.clone(), by.clone()));
        Ok(())
    }
    async fn delete_manifest(&self, _: &DocumentId) -> Result<(), LivePageStoreError> {
        *self.cleared.lock().expect("cleared") += 1;
        Ok(())
    }
}

/// Lists `lookup` only to a caller whose session it was handed.
struct SessionTools;

#[async_trait::async_trait]
impl LivePageTools for SessionTools {
    async fn list_tools(
        &self,
        _: &AuthenticatedUser,
        _: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        Err(LivePageRefusal::new(LivePageCode::Reauth, "no session"))
    }
    async fn call_tool(
        &self,
        _: &AuthenticatedUser,
        _: &McpServerId,
        _: &McpToolName,
        _: Value,
    ) -> Result<Value, LivePageRefusal> {
        Err(LivePageRefusal::new(LivePageCode::Reauth, "no session"))
    }
    async fn list_tools_as(
        &self,
        actor: LivePageActor<'_>,
        _: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        let session = actor
            .session
            .ok_or_else(|| LivePageRefusal::new(LivePageCode::Reauth, "no session"))?;
        assert_eq!(session.user_id(), &actor.user.id);
        Ok(vec![ListedTool {
            name: McpToolName::new("lookup"),
            hint: McpToolHint::ReadOnly,
            schema: None,
        }])
    }
}

fn author() -> AuthenticatedUser {
    AuthenticatedUser::new(
        UserId::new("author-1"),
        "author".to_owned(),
        "a@example.com".to_owned(),
        Vec::new(),
    )
}

fn session(user: &AuthenticatedUser) -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::new("live-pages"),
        systemprompt_identifiers::Actor::user(user.id.clone()),
    )
}

fn capabilities(json: &str) -> Capabilities {
    Capabilities::parse(json).expect("capabilities parse")
}

#[tokio::test]
async fn an_editor_records_a_checked_manifest_and_clears_it_with_an_empty_one() {
    let (live, store, user) = (live(), Manifests::default(), author());
    let context = session(&user);
    let document = DocumentId::generate();
    let declaration = Declaration {
        live: &live,
        store: &store,
        tools: &SessionTools,
        author: LivePageActor {
            user: &user,
            session: Some(&context),
        },
    };
    let page = DeclaredPage {
        document: &document,
        format: DocumentFormat::Html,
        access: AccessLevel::Edit,
    };
    let declared =
        capabilities(r#"{"mcp":{"servers":[{"server":"crm","tools":["lookup"]}]},"artifact":{}}"#);
    assert_eq!(
        declare(declaration, page, &declared)
            .await
            .expect("recorded"),
        Declared::Recorded
    );
    let written = store.written.lock().expect("written").clone();
    assert_eq!(written[0].0.capabilities, declared);
    assert_eq!(written[0].0.contract_version, CONTRACT_VERSION);
    assert_eq!(written[0].1, user.id);
    assert_eq!(
        declare(declaration, page, &capabilities("{}"))
            .await
            .expect("cleared"),
        Declared::Cleared
    );
    assert_eq!(*store.cleared.lock().expect("cleared"), 1);
}

#[tokio::test]
async fn a_declaration_is_refused_before_anything_is_written() {
    let (live, store, user) = (live(), Manifests::default(), author());
    let context = session(&user);
    let document = DocumentId::generate();
    let with = |session| Declaration {
        live: &live,
        store: &store,
        tools: &SessionTools,
        author: LivePageActor {
            user: &user,
            session,
        },
    };
    let page = |format, access| DeclaredPage {
        document: &document,
        format,
        access,
    };
    let lookup = capabilities(r#"{"mcp":{"servers":[{"server":"crm","tools":["lookup"]}]}}"#);
    let code = |result: Result<Declared, LivePageRefusal>| result.expect_err("refused").code;
    let html_edit = page(DocumentFormat::Html, AccessLevel::Edit);
    assert_eq!(
        code(
            declare(
                with(Some(&context)),
                page(DocumentFormat::Markdown, AccessLevel::Edit),
                &lookup
            )
            .await
        ),
        LivePageCode::BadRequest
    );
    assert_eq!(
        code(
            declare(
                with(Some(&context)),
                page(DocumentFormat::Html, AccessLevel::View),
                &lookup
            )
            .await
        ),
        LivePageCode::NotWriter
    );
    let unlisted = capabilities(r#"{"mcp":{"servers":[{"server":"crm","tools":["update"]}]}}"#);
    assert_eq!(
        code(declare(with(Some(&context)), html_edit, &unlisted).await),
        LivePageCode::BadRequest
    );
    let closed = capabilities(r#"{"mcp":{"servers":[{"server":"other","tools":["lookup"]}]}}"#);
    assert_eq!(
        code(declare(with(Some(&context)), html_edit, &closed).await),
        LivePageCode::BadRequest
    );
    assert_eq!(
        code(declare(with(None), html_edit, &lookup).await),
        LivePageCode::ServerUnavailable
    );
    assert!(store.written.lock().expect("written").is_empty());
}

#[tokio::test]
async fn by_default_nothing_is_reached_and_nothing_is_recorded() {
    let user = author();
    let actor = LivePageActor {
        user: &user,
        session: None,
    };
    let server = McpServerId::new("crm");
    let listed = LivePageToolsUnavailable
        .list_tools_as(actor, &server)
        .await
        .expect_err("unavailable");
    assert_eq!(listed.code, LivePageCode::ServerUnavailable);
    let called = LivePageToolsUnavailable
        .call_tool_as(actor, &server, &McpToolName::new("lookup"), json!({}))
        .await
        .expect_err("unavailable");
    assert_eq!(called.code, LivePageCode::ServerUnavailable);
    let manifest = StoredManifest {
        capabilities: Capabilities::default(),
        contract_version: CONTRACT_VERSION.to_owned(),
    };
    let document = DocumentId::generate();
    assert!(matches!(
        LivePagesStoreUnavailable
            .set_manifest(&document, &manifest, &user.id)
            .await,
        Err(LivePageStoreError::Unavailable)
    ));
}
