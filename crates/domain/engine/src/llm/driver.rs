//! Drives one open response body: bytes through the SSE parser and a protocol
//! codec's decoder, out as unified events, until the decoder completes, the
//! body fails or ends, or the call is cancelled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::VecDeque;

use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;

use crate::llm::codec::StreamDecoder;
use crate::llm::error::LlmError;
use crate::llm::event::Event;
use crate::llm::sse::{SseFrame, SseParser};
use crate::llm::stream::EventStream;
use crate::llm::transport::ByteStream;

pub fn events(
    body: ByteStream,
    decoder: Box<dyn StreamDecoder>,
    cancel: CancellationToken,
) -> EventStream {
    let driver = Driver {
        body,
        parser: SseParser::default(),
        decoder,
        pending: VecDeque::new(),
        cancel,
        done: false,
    };
    let events = futures_util::stream::unfold(driver, |mut driver| async move {
        loop {
            if let Some(item) = driver.pending.pop_front() {
                return Some((item, driver));
            }
            if driver.done {
                return None;
            }
            driver.advance().await;
        }
    });
    Box::pin(events)
}

struct Driver {
    body: ByteStream,
    parser: SseParser,
    decoder: Box<dyn StreamDecoder>,
    pending: VecDeque<Result<Event, LlmError>>,
    cancel: CancellationToken,
    done: bool,
}

impl Driver {
    async fn advance(&mut self) {
        let next = tokio::select! {
            biased;
            () = self.cancel.cancelled() => None,
            chunk = self.body.next() => Some(chunk),
        };
        match next {
            None => self.fail(LlmError::Aborted),
            Some(Some(Ok(bytes))) => {
                let frames = self.parser.push(&bytes);
                self.handle(frames);
            },
            Some(Some(Err(error))) => self.fail(LlmError::Transport(error)),
            Some(None) => {
                let frames = self.parser.finish();
                self.handle(frames);
                if !self.done {
                    self.complete();
                }
            },
        }
    }

    fn handle(&mut self, frames: Vec<SseFrame>) {
        for frame in frames {
            match self.decoder.push(&frame) {
                Ok(events) => self.pending.extend(events.into_iter().map(Ok)),
                Err(error) => return self.fail(error),
            }
            if self.decoder.is_complete() {
                return self.complete();
            }
        }
    }

    fn complete(&mut self) {
        match self.decoder.finish() {
            Ok(events) => self.pending.extend(events.into_iter().map(Ok)),
            Err(error) => self.pending.push_back(Err(error)),
        }
        self.done = true;
    }

    fn fail(&mut self, error: LlmError) {
        if matches!(error, LlmError::Aborted) {
            tracing::debug!("model stream cancelled");
        } else {
            tracing::warn!(error = %error, "model stream failed");
        }
        self.pending.push_back(Err(error));
        self.done = true;
    }
}
