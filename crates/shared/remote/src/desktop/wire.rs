//! A desktop line as a handshake [`Wire`], over the host's router and relay
//! link.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;

use crate::error::RemoteResult;
use crate::session::Wire;

use super::router::{LineId, LineTake};

/// What the desktop host gives its lines: router access under its own lock, a
/// wakeup and the link.
pub trait DesktopLines: Sync {
    // Why: `DesktopRouter::take`; the host wakes the lines it reports woken.
    fn take(&self, line: LineId) -> LineTake;
    fn reject(&self, line: LineId);
    fn seal(&self, line: LineId, ciphertext: Vec<u8>) -> Option<Vec<u8>>;
    // Why: resolves once the line has another envelope queued or has failed.
    fn changed(&self, line: LineId) -> impl Future<Output = ()> + Send;
    fn send(&self, bytes: Vec<u8>) -> impl Future<Output = RemoteResult<()>> + Send;
}

/// One desktop line's handshake view.
#[derive(Debug)]
pub struct DesktopWire<'a, H> {
    host: &'a H,
    line: LineId,
}

impl<'a, H: DesktopLines> DesktopWire<'a, H> {
    pub const fn new(host: &'a H, line: LineId) -> Self {
        Self { host, line }
    }
}

impl<H: DesktopLines> Wire for DesktopWire<'_, H> {
    async fn send(&mut self, message: Vec<u8>) -> RemoteResult<()> {
        match self.host.seal(self.line, message) {
            Some(bytes) => self.host.send(bytes).await,
            None => Err(crate::error::RemoteError::closed("gone")),
        }
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        loop {
            match self.host.take(self.line) {
                LineTake::Message(ciphertext) => return Ok(ciphertext),
                LineTake::Failed(error) => return Err(error),
                LineTake::Empty => self.host.changed(self.line).await,
            }
        }
    }

    fn rejects(&self) -> bool {
        true
    }

    fn reject(&mut self) {
        self.host.reject(self.line);
    }
}
