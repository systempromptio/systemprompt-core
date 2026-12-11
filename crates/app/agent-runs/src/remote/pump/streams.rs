//! The role's two streams: its output read a bounded line at a time, its
//! input written one control line at a time, the held calls it awaits, and
//! the clock of the launch, paused while the role waits on its owner.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::CallId;
use systemprompt_identifiers::engine::PermissionId;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite};

use super::super::clock::RoleClock;

const MAX_LINE: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 64 * 1024 * 1024;

pub(super) struct Streams {
    pub(super) output: Box<dyn AsyncBufRead + Send + Unpin>,
    pub(super) partial: Vec<u8>,
    pub(super) read: usize,
    pub(super) input: Box<dyn AsyncWrite + Send + Unpin>,
    pub(super) held: HashMap<CallId, HeldAsk>,
    pub(super) clock: RoleClock,
}

pub(super) struct HeldAsk {
    pub(super) permission: PermissionId,
}

fn oversized(what: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("the role's {what} is over its limit"),
    )
}

impl Streams {
    pub(super) async fn next_line(&mut self) -> std::io::Result<Option<String>> {
        loop {
            let available = self.output.fill_buf().await?;
            if available.is_empty() {
                if self.partial.is_empty() {
                    return Ok(None);
                }
                let rest = std::mem::take(&mut self.partial);
                return String::from_utf8(rest)
                    .map(Some)
                    .map_err(std::io::Error::other);
            }
            let newline = available.iter().position(|byte| *byte == b'\n');
            let used = newline.map_or(available.len(), |at| at + 1);
            if self.partial.len() + used > MAX_LINE {
                return Err(oversized("line"));
            }
            self.read += used;
            if self.read > MAX_OUTPUT {
                return Err(oversized("output"));
            }
            self.partial.extend_from_slice(&available[..used]);
            self.output.consume(used);
            if newline.is_some() {
                let mut line = std::mem::take(&mut self.partial);
                line.pop();
                return String::from_utf8(line)
                    .map(Some)
                    .map_err(std::io::Error::other);
            }
        }
    }
}
