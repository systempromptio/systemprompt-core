//! The server-sent event framing of a live channel: lines of `event:`,
//! `data:` and `id:` fields, a blank line ending each frame.
//!
//! Comment lines and unknown fields are ignored, several `data:` lines join
//! with newlines, and a frame without data or a name is not dispatched. A
//! partial line waits for the next chunk; a frame that grows past a mebibyte
//! fails the parse.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

const FRAME_LIMIT: usize = 1024 * 1024;
const DEFAULT_EVENT: &str = "message";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) event: String,
    pub(crate) data: String,
    pub(crate) id: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct FrameParser {
    pending: Vec<u8>,
    held: usize,
    event: Option<String>,
    data: Vec<String>,
    id: Option<String>,
}

impl FrameParser {
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Option<Vec<Frame>> {
        self.pending.extend_from_slice(chunk);
        let mut frames = Vec::new();
        while let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
            let raw: Vec<u8> = self.pending.drain(..=end).collect();
            let line = String::from_utf8_lossy(&raw);
            let line = line.trim_end_matches(['\n', '\r']);
            self.held = self.held.saturating_add(line.len());
            if let Some(frame) = self.line(line) {
                frames.push(frame);
            }
        }
        if self.pending.len().saturating_add(self.held) > FRAME_LIMIT {
            return None;
        }
        Some(frames)
    }

    fn line(&mut self, line: &str) -> Option<Frame> {
        if line.is_empty() {
            return self.dispatch();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = line.split_once(':').map_or((line, ""), |(field, value)| {
            (field, value.strip_prefix(' ').unwrap_or(value))
        });
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => self.data.push(value.to_owned()),
            "id" => self.id = Some(value.to_owned()),
            _ => {},
        }
        None
    }

    fn dispatch(&mut self) -> Option<Frame> {
        self.held = 0;
        let event = self.event.take();
        let id = self.id.take();
        if self.data.is_empty() {
            return None;
        }
        let data = std::mem::take(&mut self.data).join("\n");
        Some(Frame {
            event: event.unwrap_or_else(|| DEFAULT_EVENT.to_owned()),
            data,
            id,
        })
    }
}
