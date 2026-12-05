use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt::engine::llm::{
    Event, LlmError, ProtocolCodec, ProtocolCodecs, Request, SseFrame, StreamDecoder,
};
use systemprompt::engine::run::extension::{EngineExtension, ExtensionId, ExtensionMetadata};
use systemprompt_identifiers::engine::ModelProtocolId;
use url::PathSegmentsMut;

fn protocol() -> ModelProtocolId {
    ModelProtocolId::try_new("fixture_proto").expect("protocol id")
}

struct FixtureCodec {
    id: ModelProtocolId,
}

impl ProtocolCodec for FixtureCodec {
    fn id(&self) -> &ModelProtocolId {
        &self.id
    }

    fn body(&self, _request: &Request) -> Value {
        json!({ "fixture": true })
    }

    fn path(&self, segments: &mut PathSegmentsMut<'_>) {
        segments.push("fixture");
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(FixtureDecoder::default())
    }
}

#[derive(Default)]
struct FixtureDecoder {
    done: bool,
}

impl StreamDecoder for FixtureDecoder {
    fn push(&mut self, frame: &SseFrame) -> Result<Vec<Event>, LlmError> {
        if frame.event.as_deref() == Some("done") {
            self.done = true;
            return Ok(Vec::new());
        }
        Ok(vec![Event::TextDelta(frame.data.clone())])
    }

    fn finish(&mut self) -> Result<Vec<Event>, LlmError> {
        Ok(Vec::new())
    }

    fn is_complete(&self) -> bool {
        self.done
    }
}

struct FixtureExtension;

impl EngineExtension for FixtureExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(
            ExtensionId::try_new("fixture").expect("extension id"),
            "fixture",
        )
    }

    fn codecs(&self) -> Vec<Arc<dyn ProtocolCodec>> {
        vec![Arc::new(FixtureCodec { id: protocol() })]
    }
}

fn frame(event: Option<&str>, data: &str) -> SseFrame {
    SseFrame {
        event: event.map(str::to_owned),
        data: data.to_owned(),
    }
}

#[test]
fn an_extension_codec_joins_the_core_codecs_and_decodes_its_stream() {
    let codecs = FixtureExtension
        .codecs()
        .into_iter()
        .fold(ProtocolCodecs::core(), ProtocolCodecs::with);
    assert_eq!(codecs.ids().len(), 3);
    let codec = codecs.get(&protocol()).expect("fixture codec");
    let mut decoder = codec.decoder();
    let mut text = String::new();
    for frame in [
        frame(None, "hello "),
        frame(None, "fixture"),
        frame(Some("done"), ""),
    ] {
        for event in decoder.push(&frame).expect("decoded") {
            if let Event::TextDelta(delta) = event {
                text.push_str(&delta);
            }
        }
    }
    assert!(decoder.is_complete());
    assert_eq!(text, "hello fixture");
}

#[test]
fn a_protocol_no_codec_serves_is_refused() {
    let unknown = ModelProtocolId::try_new("unserved").expect("protocol id");
    assert!(matches!(
        ProtocolCodecs::core().get(&unknown),
        Err(LlmError::UnknownProtocol { .. })
    ));
}

#[test]
fn a_codec_never_replaces_a_protocol_already_offered() {
    let first = ProtocolCodecs::core().with(Arc::new(FixtureCodec { id: protocol() }));
    let again = first
        .clone()
        .with(Arc::new(FixtureCodec { id: protocol() }));
    assert_eq!(again.ids().len(), first.ids().len());
}
