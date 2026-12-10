use serde_json::json;
use systemprompt_engine::llm::{Event, FinishReason, LlmError, Usage, WebSource};

use crate::llm::support::{decode, messages};

const TOOL_STREAM: &str = concat!(
    "event: message_start\n",
    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"model\":\"claude-test\",\"usage\":{\"input_tokens\":120,\"cache_read_input_tokens\":1000,\"cache_creation_input_tokens\":30,\"output_tokens\":1}}}\n\n",
    "event: ping\n",
    "data: {\"type\":\"ping\"}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\",\"signature\":\"\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Need the file.\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"sig-abc\"}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Reading it.\"}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_01\",\"name\":\"read\",\"input\":{}}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\": \"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\\\"src/main.rs\\\"}\"}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
    "event: message_delta\n",
    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":58}}\n\n",
    "event: message_stop\n",
    "data: {\"type\":\"message_stop\"}\n\n",
);

#[tokio::test]
async fn tool_stream_decodes_to_unified_events() {
    let expected = vec![
        Event::ReasoningDelta {
            text: "Need the file.".into(),
            signature: None,
        },
        Event::ReasoningDelta {
            text: String::new(),
            signature: Some("sig-abc".into()),
        },
        Event::TextDelta("Reading it.".into()),
        Event::ToolCallStart {
            id: "toolu_01".into(),
            name: "read".into(),
        },
        Event::ToolCallDelta {
            id: "toolu_01".into(),
            fragment: "{\"path\": ".into(),
        },
        Event::ToolCallDelta {
            id: "toolu_01".into(),
            fragment: "\"src/main.rs\"}".into(),
        },
        Event::ToolCallEnd {
            id: "toolu_01".into(),
            name: "read".into(),
            input: json!({"path": "src/main.rs"}),
            malformed: None,
        },
        Event::Usage(Usage {
            input: 1_150,
            output: 58,
            reasoning: 0,
            cache_read: 1_000,
            cache_write: 30,
        }),
        Event::Finish {
            reason: FinishReason::ToolCalls,
        },
    ];
    for size in [1, 7, 64, TOOL_STREAM.len()] {
        let events = decode(messages(), TOOL_STREAM, size).await.unwrap();
        assert_eq!(events, expected, "chunk size {size}");
    }
}

#[tokio::test]
async fn stream_without_terminal_event_is_truncated() {
    let cut = TOOL_STREAM.split("event: message_delta").next().unwrap();
    assert!(matches!(
        decode(messages(), cut, 13).await,
        Err(LlmError::Truncated)
    ));
}

#[tokio::test]
async fn missing_message_stop_still_finishes_after_stop_reason() {
    let cut = TOOL_STREAM.split("event: message_stop").next().unwrap();
    let events = decode(messages(), cut, 9).await.unwrap();
    assert_eq!(
        events.last(),
        Some(&Event::Finish {
            reason: FinishReason::ToolCalls
        })
    );
}

#[tokio::test]
async fn in_stream_errors_surface() {
    let stream = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
    assert!(matches!(
        decode(messages(), stream, 5).await,
        Err(LlmError::Provider { kind: Some(ref kind), ref message })
            if kind == "overloaded_error" && message == "Overloaded"
    ));
}

#[tokio::test]
async fn redacted_reasoning_and_unknown_stop_reason_pass_through() {
    let stream = concat!(
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"redacted_thinking\",\"data\":\"opaque\"}}\n\n",
        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"something_new\"}}\n\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    let events = decode(messages(), stream, 11).await.unwrap();
    assert_eq!(
        events,
        vec![
            Event::RedactedReasoning {
                data: "opaque".into()
            },
            Event::Finish {
                reason: FinishReason::Other("something_new".into())
            },
        ]
    );
}

const SEARCH_STREAM: &str = concat!(
    "event: message_start\n",
    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_2\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"model\":\"claude-test\",\"usage\":{\"input_tokens\":40,\"output_tokens\":1}}}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"server_tool_use\",\"id\":\"srvtoolu_01\",\"name\":\"web_search\",\"input\":{}}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"query\\\": \\\"rust 2024\\\"}\"}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"web_search_tool_result\",\"tool_use_id\":\"srvtoolu_01\",\"content\":[{\"type\":\"web_search_result\",\"url\":\"https://example.com/a\",\"title\":\"Page A\",\"encrypted_content\":\"x\"},{\"type\":\"web_search_result\",\"url\":\"\",\"title\":\"No address\"},{\"type\":\"web_search_result\",\"url\":\"https://example.com/b\"}]}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
    "event: content_block_start\n",
    "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
    "event: content_block_delta\n",
    "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"text_delta\",\"text\":\"Page A says so.\"}}\n\n",
    "event: content_block_stop\n",
    "data: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
    "event: message_delta\n",
    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":12}}\n\n",
    "event: message_stop\n",
    "data: {\"type\":\"message_stop\"}\n\n",
);

#[tokio::test]
async fn a_provider_run_search_yields_its_pages_and_no_tool_call() {
    let events = decode(messages(), SEARCH_STREAM, 64).await.unwrap();
    let sources: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Sources(_)))
        .collect();
    assert_eq!(
        sources,
        vec![&Event::Sources(vec![
            WebSource {
                title: "Page A".into(),
                url: "https://example.com/a".into(),
                cited: false,
            },
            WebSource {
                title: String::new(),
                url: "https://example.com/b".into(),
                cited: false,
            },
        ])]
    );
    assert!(events.contains(&Event::TextDelta("Page A says so.".into())));
    assert!(
        !events.iter().any(|event| matches!(
            event,
            Event::ToolCallStart { .. } | Event::ToolCallEnd { .. }
        )),
        "the provider ran the search; the engine has no call to run"
    );
}

#[tokio::test]
async fn a_failed_provider_search_yields_no_pages() {
    let failed = SEARCH_STREAM.replace(
        "\"content\":[{\"type\":\"web_search_result\",\"url\":\"https://example.com/a\",\"title\":\"Page A\",\"encrypted_content\":\"x\"},{\"type\":\"web_search_result\",\"url\":\"\",\"title\":\"No address\"},{\"type\":\"web_search_result\",\"url\":\"https://example.com/b\"}]",
        "\"content\":{\"type\":\"web_search_tool_result_error\",\"error_code\":\"max_uses_exceeded\"}",
    );
    assert_ne!(failed, SEARCH_STREAM);
    let events = decode(messages(), &failed, 64).await.unwrap();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::Sources(_)))
    );
}

#[tokio::test]
async fn a_citation_in_the_answer_names_its_page_as_cited() {
    let cited = SEARCH_STREAM.replace(
        "\"delta\":{\"type\":\"text_delta\",\"text\":\"Page A says so.\"}}\n\n",
        "\"delta\":{\"type\":\"text_delta\",\"text\":\"Page A says so.\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"citations_delta\",\"citation\":{\"type\":\"web_search_result_location\",\"url\":\"https://example.com/a\",\"title\":\"Page A\",\"cited_text\":\"so\"}}}\n\n",
    );
    assert_ne!(cited, SEARCH_STREAM);
    let events = decode(messages(), &cited, 64).await.unwrap();
    assert!(events.contains(&Event::Sources(vec![WebSource {
        title: "Page A".into(),
        url: "https://example.com/a".into(),
        cited: true,
    }])));
}
