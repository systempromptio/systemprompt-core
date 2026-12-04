use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt::engine::llm::{MessagesCodec, ProtocolCodec, Request, StreamDecoder};
use systemprompt::engine::run::extension::{PromptContext, PromptSection};
use systemprompt::engine::run::{
    Answer, EnabledExtensions, Endpoint, EngineExtension, ExtensionId, ExtensionMetadata,
    ExtensionTool, GovernError, Governor, McpSpec, ModelCall, ResponseAction, ToolCall, Usage,
    Verdict,
};
use systemprompt::engine::tools::{Tool, ToolContext, ToolError, ToolOutput};
use systemprompt_identifiers::engine::ModelProtocolId;
use systemprompt_models::session::run::{ModelSpec, Supports};
use url::{PathSegmentsMut, Url};

pub(super) const MODEL: &str = "fixture-model";
pub(super) const TOOL: &str = "fixture_echo";

fn protocol() -> ModelProtocolId {
    ModelProtocolId::try_new("fixture_proto").expect("protocol id")
}

fn extension_id() -> ExtensionId {
    ExtensionId::try_new("fixture").expect("extension id")
}

struct ProxiedCodec {
    id: ModelProtocolId,
    inner: MessagesCodec,
    bodies: Arc<AtomicUsize>,
}

impl ProtocolCodec for ProxiedCodec {
    fn id(&self) -> &ModelProtocolId {
        &self.id
    }

    fn body(&self, request: &Request) -> Value {
        self.bodies.fetch_add(1, Ordering::SeqCst);
        self.inner.body(request)
    }

    fn path(&self, segments: &mut PathSegmentsMut<'_>) {
        self.inner.path(segments);
    }

    fn headers(&self) -> Vec<(String, String)> {
        self.inner.headers()
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        self.inner.decoder()
    }
}

struct Echo;

#[async_trait]
impl Tool for Echo {
    fn name(&self) -> &str {
        TOOL
    }

    fn description(&self) -> String {
        "Echoes its text back.".to_owned()
    }

    fn schema(&self) -> Value {
        json!({"type": "object", "properties": {"text": {"type": "string"}}})
    }

    async fn run(&self, input: Value, _ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let text = input["text"].as_str().unwrap_or_default();
        Ok(ToolOutput::new("echo", format!("fixture echoed {text}")))
    }
}

pub(super) struct FixtureEngine {
    pub(super) bodies: Arc<AtomicUsize>,
}

impl EngineExtension for FixtureEngine {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(extension_id(), "fixture")
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        vec![ExtensionTool::asking_itself(Arc::new(Echo), TOOL)]
    }

    fn prompt_sections(&self, _step: &PromptContext<'_>) -> Vec<PromptSection> {
        vec![PromptSection {
            heading: "Fixture notes".to_owned(),
            text: "The fixture is listening.".to_owned(),
        }]
    }

    fn codecs(&self) -> Vec<Arc<dyn ProtocolCodec>> {
        vec![Arc::new(ProxiedCodec {
            id: protocol(),
            inner: MessagesCodec::default(),
            bodies: Arc::clone(&self.bodies),
        })]
    }
}

pub(super) struct FixtureGovernor {
    pub(super) base: Url,
    pub(super) token: String,
}

#[async_trait]
impl Governor for FixtureGovernor {
    fn models(&self) -> Vec<ModelSpec> {
        vec![ModelSpec {
            cost: None,
            provider: None,
            id: MODEL.to_owned(),
            name: "Fixture model".to_owned(),
            protocol: protocol(),
            context_window: 200_000,
            max_output: 8_192,
            supports: Supports {
                tool_calls: true,
                ..Supports::default()
            },
            effort: Vec::new(),
        }]
    }

    fn mcp_servers(&self) -> Vec<McpSpec> {
        Vec::new()
    }

    async fn authorize(&self, _call: &ModelCall) -> Result<Endpoint, GovernError> {
        let mut endpoint = Endpoint::new(self.base.clone());
        endpoint
            .headers
            .push(("authorization".to_owned(), format!("Bearer {}", self.token)));
        Ok(endpoint)
    }

    async fn response(&self, _call: &ModelCall, _answer: Answer, _attempt: u32) -> ResponseAction {
        ResponseAction::Continue
    }

    async fn step_finished(&self, _call: &ModelCall, _usage: &Usage) {}

    async fn tool_before(&self, _call: &ToolCall) -> Verdict {
        Verdict::Allow
    }

    fn extensions(&self) -> Option<EnabledExtensions> {
        Some(EnabledExtensions::from_iter([extension_id()]))
    }

    fn generation(&self) -> u64 {
        1
    }
}
