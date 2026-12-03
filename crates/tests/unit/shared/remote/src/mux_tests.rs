//! Streams, credit and WebSocket messages between two multiplexers.

use systemprompt_remote::RemoteError;
use systemprompt_remote::frame::{FRAME_MAX_PAYLOAD, Frame, FrameFlags, FrameKind, Outgoing};
use systemprompt_remote::mux::{
    InboundChunk, MAX_WS_MESSAGE, MessageAssembler, Mux, MuxEvent, OpenRequest, OutboundMessage,
    STREAM_WINDOW, StreamHeaders, WsMessage, chunk_cost,
};

fn as_frame(outgoing: Outgoing) -> Frame {
    Frame {
        kind: outgoing.kind,
        flags: outgoing.flags,
        stream: outgoing.stream,
        seq: 1,
        ack: 0,
        payload: outgoing.payload,
    }
}

fn carry(from: &mut Mux, to: &mut Mux) -> usize {
    let mut moved = 0;
    while let Some(outgoing) = from.poll_outgoing() {
        to.receive(as_frame(outgoing));
        moved += 1;
    }
    moved
}

fn events(mux: &mut Mux) -> Vec<MuxEvent> {
    std::iter::from_fn(|| mux.poll_event()).collect()
}

fn pair() -> (Mux, Mux) {
    let phone = Mux::new(true);
    let mut desktop = Mux::new(false);
    desktop.serve(true);
    (phone, desktop)
}

fn data_bytes(events: &[MuxEvent]) -> usize {
    events
        .iter()
        .map(|event| match event {
            MuxEvent::Data { chunk, .. } => chunk.payload.len(),
            _ => 0,
        })
        .sum()
}

#[test]
fn an_http_request_and_a_body_larger_than_the_window_cross_with_credit() {
    let (mut phone, mut desktop) = pair();
    let stream = phone
        .fetch("POST", "/v1/upload", StreamHeaders::new(), true)
        .unwrap();
    assert_eq!(stream, 1);
    carry(&mut phone, &mut desktop);
    let opened = events(&mut desktop);
    assert!(
        matches!(&opened[0], MuxEvent::Opened { stream: 1, request: OpenRequest::Http { method, .. } } if method == "POST")
    );
    let body = vec![9u8; 600 * 1024];
    let mut sent = phone.write(stream, &body).unwrap();
    assert_eq!(sent, STREAM_WINDOW as usize);
    assert_eq!(phone.write(stream, &body[sent..]).unwrap(), 0);
    let mut received = 0;
    while sent < body.len() {
        carry(&mut phone, &mut desktop);
        let arrived = events(&mut desktop);
        let bytes = data_bytes(&arrived);
        received += bytes;
        for event in arrived {
            if let MuxEvent::Data { stream, chunk } = event {
                desktop.consumed(stream, chunk.cost);
            }
        }
        carry(&mut desktop, &mut phone);
        assert!(
            events(&mut phone)
                .iter()
                .any(|event| matches!(event, MuxEvent::Credit { stream: 1 }))
        );
        sent += phone.write(stream, &body[sent..]).unwrap();
    }
    phone.finish(stream).unwrap();
    carry(&mut phone, &mut desktop);
    let rest = events(&mut desktop);
    received += data_bytes(&rest);
    assert_eq!(received, body.len());
    assert!(
        rest.iter()
            .any(|event| matches!(event, MuxEvent::Finished { stream: 1 }))
    );
    desktop
        .respond(
            1,
            201,
            StreamHeaders::from([("x".to_owned(), "y".to_owned())]),
        )
        .unwrap();
    desktop.write(1, b"done").unwrap();
    desktop.finish(1).unwrap();
    desktop.finished(1);
    assert_eq!(desktop.open_count(), 0);
    carry(&mut desktop, &mut phone);
    let answer = events(&mut phone);
    assert!(
        matches!(&answer[0], MuxEvent::Head { head, .. } if head.status == 201 && head.headers["x"] == "y")
    );
    assert_eq!(data_bytes(&answer), 4);
    assert_eq!(phone.open_count(), 0);
}

#[test]
fn many_streams_stay_separate_and_ids_alternate_by_side() {
    let (mut phone, mut desktop) = pair();
    let ids: Vec<u32> = (0..5)
        .map(|_| {
            phone
                .fetch("GET", "/x", StreamHeaders::new(), false)
                .unwrap()
        })
        .collect();
    assert_eq!(ids, vec![1, 3, 5, 7, 9]);
    carry(&mut phone, &mut desktop);
    for id in &ids {
        desktop.respond(*id, 200, StreamHeaders::new()).unwrap();
        desktop.write(*id, id.to_string().as_bytes()).unwrap();
        desktop.finish(*id).unwrap();
    }
    events(&mut desktop);
    assert_eq!(desktop.open_count(), 0);
    carry(&mut desktop, &mut phone);
    for event in events(&mut phone) {
        if let MuxEvent::Data { stream, chunk } = event {
            assert_eq!(chunk.payload, stream.to_string().into_bytes());
        }
    }
    let mut lone = Mux::new(false);
    lone.serve(true);
    assert_eq!(
        lone.fetch("GET", "/", StreamHeaders::new(), false).unwrap(),
        2
    );
}

#[test]
fn a_websocket_message_spends_credit_and_waits_at_the_window() {
    let (mut phone, mut desktop) = pair();
    let stream = phone
        .websocket("/ws", StreamHeaders::new(), vec!["chat".to_owned()])
        .unwrap();
    carry(&mut phone, &mut desktop);
    events(&mut desktop);
    desktop
        .accept_websocket(stream, Some("chat".to_owned()))
        .unwrap();
    carry(&mut desktop, &mut phone);
    assert!(
        matches!(&events(&mut phone)[0], MuxEvent::Head { head, .. } if head.status == 101 && head.protocol.as_deref() == Some("chat"))
    );
    let mut message = OutboundMessage::new(WsMessage::Binary(vec![5; 300 * 1024]));
    assert!(!phone.send_message(stream, &mut message).unwrap());
    carry(&mut phone, &mut desktop);
    let mut assembler = MessageAssembler::default();
    let mut whole = None;
    for event in events(&mut desktop) {
        if let MuxEvent::Data { chunk, .. } = event {
            assert!(chunk.flags.contains(FrameFlags::MORE));
            assert_eq!(assembler.push(&chunk).unwrap(), None);
            desktop.consumed(stream, chunk.cost);
        }
    }
    carry(&mut desktop, &mut phone);
    assert!(phone.send_message(stream, &mut message).unwrap());
    carry(&mut phone, &mut desktop);
    for event in events(&mut desktop) {
        if let MuxEvent::Data { chunk, .. } = event {
            whole = assembler.push(&chunk).unwrap().or(whole);
        }
    }
    assert_eq!(whole, Some(WsMessage::Binary(vec![5; 300 * 1024])));
    let mut text = OutboundMessage::new(WsMessage::Text("hola".to_owned()));
    let mut empty = OutboundMessage::new(WsMessage::Binary(Vec::new()));
    assert!(desktop.send_message(stream, &mut text).unwrap());
    assert!(desktop.send_message(stream, &mut empty).unwrap());
    carry(&mut desktop, &mut phone);
    let mut assembler = MessageAssembler::default();
    let messages: Vec<WsMessage> = events(&mut phone)
        .into_iter()
        .filter_map(|event| match event {
            MuxEvent::Data { chunk, .. } => assembler.push(&chunk).unwrap(),
            _ => None,
        })
        .collect();
    assert_eq!(
        messages,
        vec![
            WsMessage::Text("hola".to_owned()),
            WsMessage::Binary(Vec::new())
        ]
    );
}

#[test]
fn the_assembler_refuses_oversized_messages_and_invalid_text() {
    let chunk = |payload: Vec<u8>, flags| InboundChunk {
        cost: chunk_cost(payload.len(), flags),
        payload,
        flags,
    };
    let mut assembler = MessageAssembler::default();
    assert_eq!(
        assembler
            .push(&chunk(vec![0; MAX_WS_MESSAGE], FrameFlags::MORE))
            .unwrap(),
        None
    );
    assert_eq!(
        assembler.push(&chunk(vec![0; 1], FrameFlags::NONE)),
        Err("message-too-large")
    );
    assert_eq!(
        assembler.push(&chunk(vec![0xc3], FrameFlags::TEXT)),
        Err("protocol")
    );
    let mut phone = Mux::new(true);
    let stream = phone
        .websocket("/ws", StreamHeaders::new(), Vec::new())
        .unwrap();
    let mut huge = OutboundMessage::new(WsMessage::Binary(vec![0; MAX_WS_MESSAGE + 1]));
    assert_eq!(
        phone.send_message(stream, &mut huge).unwrap_err(),
        RemoteError::reset(stream, "message-too-large")
    );
}

#[test]
fn empty_data_frames_spend_credit_and_only_the_final_one_is_free() {
    assert_eq!(chunk_cost(0, FrameFlags::NONE), 1);
    assert_eq!(chunk_cost(0, FrameFlags::FIN), 0);
    assert_eq!(chunk_cost(5, FrameFlags::FIN), 5);
    let (mut phone, mut desktop) = pair();
    let stream = phone
        .fetch("POST", "/", StreamHeaders::new(), true)
        .unwrap();
    carry(&mut phone, &mut desktop);
    events(&mut desktop);
    let flood = Frame {
        kind: FrameKind::Data,
        flags: FrameFlags::NONE,
        stream,
        seq: 1,
        ack: 0,
        payload: Vec::new(),
    };
    for _ in 0..STREAM_WINDOW {
        desktop.receive(flood.clone());
    }
    assert!(desktop.is_open(stream));
    desktop.receive(flood);
    assert!(!desktop.is_open(stream));
    let resets: Vec<Outgoing> = std::iter::from_fn(|| desktop.poll_outgoing()).collect();
    assert_eq!(resets.last().unwrap().payload, b"flow-control");
}

#[test]
fn a_credit_grant_past_the_window_resets_the_stream() {
    let (mut phone, _) = pair();
    let stream = phone.fetch("GET", "/", StreamHeaders::new(), true).unwrap();
    phone.poll_outgoing();
    let grant = Frame {
        kind: FrameKind::Credit,
        flags: FrameFlags::NONE,
        stream,
        seq: 1,
        ack: 0,
        payload: 1u32.to_be_bytes().to_vec(),
    };
    phone.receive(grant);
    assert!(
        matches!(&events(&mut phone)[0], MuxEvent::Failed { error, .. } if *error == RemoteError::reset(stream, "flow-control"))
    );
    assert_eq!(phone.poll_outgoing().unwrap().payload, b"flow-control");
}

#[test]
fn an_open_request_or_a_head_too_large_for_a_frame_fails_typed() {
    let (mut phone, mut desktop) = pair();
    let headers = StreamHeaders::from([("big".to_owned(), "x".repeat(FRAME_MAX_PAYLOAD))]);
    assert_eq!(
        phone.fetch("GET", "/", headers.clone(), false).unwrap_err(),
        RemoteError::reset(0, "headers-too-large")
    );
    assert_eq!(phone.open_count(), 0);
    assert!(!phone.has_outgoing());
    let stream = phone
        .fetch("GET", "/", StreamHeaders::new(), false)
        .unwrap();
    carry(&mut phone, &mut desktop);
    events(&mut desktop);
    assert_eq!(
        desktop.respond(stream, 200, headers).unwrap_err(),
        RemoteError::reset(stream, "headers-too-large")
    );
    carry(&mut desktop, &mut phone);
    assert!(
        matches!(&events(&mut phone)[0], MuxEvent::Failed { error, .. } if *error == RemoteError::reset(stream, "headers-too-large"))
    );
}

#[test]
fn cancelling_a_fetch_or_an_upgrade_resets_the_stream_on_both_sides() {
    let (mut phone, mut desktop) = pair();
    let stream = phone
        .fetch("GET", "/sse", StreamHeaders::new(), false)
        .unwrap();
    let socket = phone
        .websocket("/ws", StreamHeaders::new(), Vec::new())
        .unwrap();
    carry(&mut phone, &mut desktop);
    events(&mut desktop);
    phone.cancel(stream);
    phone.cancel(socket);
    carry(&mut phone, &mut desktop);
    assert_eq!(desktop.open_count(), 0);
    assert_eq!(
        desktop.write(stream, b"late").unwrap_err(),
        RemoteError::reset(stream, "finished")
    );
    let failed: Vec<MuxEvent> = events(&mut desktop);
    assert!(failed.iter().all(
        |event| matches!(event, MuxEvent::Failed { error, .. } if error.tag() == "StreamReset")
    ));
    assert_eq!(failed.len(), 2);
}

#[test]
fn a_rejected_upgrade_leaves_no_stream_on_either_side() {
    let (mut phone, mut desktop) = pair();
    let stream = phone
        .websocket("/ws", StreamHeaders::new(), Vec::new())
        .unwrap();
    carry(&mut phone, &mut desktop);
    events(&mut desktop);
    desktop.reject_websocket(stream, 403).unwrap();
    assert_eq!(desktop.open_count(), 0);
    carry(&mut desktop, &mut phone);
    assert_eq!(phone.open_count(), 0);
    assert!(events(&mut phone).iter().any(|event| matches!(event, MuxEvent::Failed { error, .. } if *error == RemoteError::reset(stream, "rejected:403"))));
}

#[test]
fn an_early_answer_refuses_the_rest_of_the_upload_with_no_error() {
    let (mut phone, mut desktop) = pair();
    let stream = phone
        .fetch("POST", "/upload", StreamHeaders::new(), true)
        .unwrap();
    phone.write(stream, &vec![1; 1024 * 1024]).unwrap();
    carry(&mut phone, &mut desktop);
    events(&mut desktop);
    desktop.respond(stream, 413, StreamHeaders::new()).unwrap();
    desktop.finish(stream).unwrap();
    desktop.finished(stream);
    assert_eq!(desktop.open_count(), 0);
    carry(&mut desktop, &mut phone);
    let seen = events(&mut phone);
    assert!(seen.iter().any(|event| matches!(event, MuxEvent::Failed { error, keep_inbound: true, .. } if *error == RemoteError::reset(stream, "no-error"))));
    assert_eq!(phone.open_count(), 0);
    assert_eq!(
        phone.write(stream, b"more").unwrap_err().tag(),
        "StreamReset"
    );
}

#[test]
fn opens_the_peer_may_not_make_are_refused() {
    let (mut phone, mut desktop) = pair();
    let open = |stream: u32, payload: &[u8]| Frame {
        kind: FrameKind::Open,
        flags: FrameFlags::NONE,
        stream,
        seq: 1,
        ack: 0,
        payload: payload.to_vec(),
    };
    let valid = br#"{"type":"http","method":"GET","path":"/","headers":{}}"#;
    desktop.receive(open(2, valid));
    desktop.receive(open(0, valid));
    desktop.receive(open(3, b"nope"));
    let codes: Vec<Vec<u8>> = std::iter::from_fn(|| desktop.poll_outgoing())
        .map(|frame| frame.payload)
        .collect();
    assert_eq!(
        codes,
        vec![
            b"protocol".to_vec(),
            b"protocol".to_vec(),
            b"protocol".to_vec()
        ]
    );
    phone.receive(open(2, valid));
    assert_eq!(phone.poll_outgoing().unwrap().payload, b"refused");
    let close = RemoteError::closed("revoked");
    let stream = phone
        .fetch("GET", "/", StreamHeaders::new(), false)
        .unwrap();
    phone.close(&close);
    assert!(
        matches!(events(&mut phone).last(), Some(MuxEvent::Failed { error, .. }) if *error == close)
    );
    assert_eq!(
        phone
            .fetch("GET", "/", StreamHeaders::new(), false)
            .unwrap_err(),
        close
    );
    assert!(!phone.is_open(stream));
}
