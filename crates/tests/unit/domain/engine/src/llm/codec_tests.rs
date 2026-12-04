use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt_engine::llm::{
    ChatCodec, Event, LlmError, MessagesCodec, ProtocolCodec, ProtocolCodecs, Request, SseFrame,
    StreamDecoder, prepare,
};
use systemprompt_models::session::run::{ModelProtocolId, ModelSpec};
use url::PathSegmentsMut;

use crate::llm::support::{Canned, endpoint, model, open};

struct Fixture {
    id: ModelProtocolId,
}

impl Fixture {
    fn new() -> Self {
        Self {
            id: ModelProtocolId::new("fixture-proto"),
        }
    }
}

struct FixtureDecoder {
    done: bool,
}

impl StreamDecoder for FixtureDecoder {
    fn push(&mut self, frame: &SseFrame) -> Result<Vec<Event>, LlmError> {
        if frame.data.trim() == "end" {
            self.done = true;
            return Ok(Vec::new());
        }
        Ok(vec![Event::TextDelta(frame.data.clone())])
    }

    fn finish(&mut self) -> Result<Vec<Event>, LlmError> {
        if self.done {
            Ok(Vec::new())
        } else {
            Err(LlmError::Truncated)
        }
    }

    fn is_complete(&self) -> bool {
        self.done
    }
}

impl ProtocolCodec for Fixture {
    fn id(&self) -> &ModelProtocolId {
        &self.id
    }

    fn body(&self, request: &Request) -> Value {
        json!({ "fixture": request.model.id })
    }

    fn path(&self, segments: &mut PathSegmentsMut<'_>) {
        segments.push("fixture");
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![("x-fixture".to_owned(), "1".to_owned())]
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(FixtureDecoder { done: false })
    }
}

fn fixture_model() -> ModelSpec {
    model(ModelProtocolId::new("fixture-proto"))
}

#[test]
fn the_core_codecs_keep_the_stored_protocol_names() {
    assert_eq!(MessagesCodec::default().id().as_str(), "messages");
    assert_eq!(ChatCodec::default().id().as_str(), "chat_completions");
    let spec: ModelSpec = serde_json::from_value(json!({
        "id": "m",
        "name": "M",
        "protocol": "chat_completions",
    }))
    .unwrap();
    assert_eq!(spec.protocol.as_str(), ChatCodec::ID);
    assert_eq!(
        serde_json::to_value(&spec).unwrap()["protocol"],
        json!("chat_completions")
    );
}

#[test]
fn a_protocol_no_codec_serves_is_refused() {
    let codecs = ProtocolCodecs::core();
    let unknown = ModelProtocolId::new("fixture-proto");
    assert!(matches!(
        codecs.get(&unknown),
        Err(LlmError::UnknownProtocol { protocol }) if protocol == unknown
    ));
}

#[test]
fn a_contributed_codec_never_replaces_one_already_offered() {
    let codecs = ProtocolCodecs::core()
        .with(Arc::new(Fixture::new()))
        .with(Arc::new(MessagesCodec::default()));
    let ids: Vec<&str> = codecs
        .ids()
        .into_iter()
        .map(ModelProtocolId::as_str)
        .collect();
    assert_eq!(ids, ["messages", "chat_completions", "fixture-proto"]);
}

#[test]
fn a_contributed_codec_shapes_its_own_request() {
    let codec = Fixture::new();
    let request = Request::new(fixture_model());
    let prepared = prepare(&codec, &endpoint("https://gw.example/v1"), &request).unwrap();
    assert_eq!(prepared.url.as_str(), "https://gw.example/v1/fixture");
    assert!(
        prepared
            .headers
            .iter()
            .any(|(k, v)| k == "x-fixture" && v == "1")
    );
    let body: Value = serde_json::from_slice(&prepared.body).unwrap();
    assert_eq!(body["fixture"], json!("m"));
}

#[tokio::test]
async fn a_contributed_codec_decodes_its_stream_and_core_refuses_its_protocol() {
    let transport = Canned::new(200, &["data: hello\n\n", "data: end\n\n"]);
    let refused = open(&transport, ModelProtocolId::new("fixture-proto")).await;
    assert!(matches!(refused, Err(LlmError::UnknownProtocol { .. })));
    let codecs = ProtocolCodecs::core().with(Arc::new(Fixture::new()));
    let codec = codecs.get(&fixture_model().protocol).unwrap();
    let mut decoder = codec.decoder();
    let frame = SseFrame {
        event: None,
        data: "hello".to_owned(),
    };
    let decoded = decoder.push(&frame).unwrap();
    assert!(matches!(decoded.as_slice(), [Event::TextDelta(text)] if text == "hello"));
    assert!(!decoder.is_complete());
    assert!(matches!(decoder.finish(), Err(LlmError::Truncated)));
}
