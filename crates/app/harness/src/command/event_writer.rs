//! [`EventWriter`]: the writer of a headless run's event stream.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{self, Write};

use systemprompt_models::session::MessageWithParts;
use systemprompt_models::sessions::RemoteRoleLine;

use crate::command::engine_lineage::Lineage;
use crate::command::engine_record::Streamed;
use crate::command::event::RunEvent;
use crate::command::session::SessionProjection;

/// Writes events as JSON lines, flushing after each so a reader sees a line as
/// soon as it is written.
///
/// A writer made with [`EventWriter::session`] writes the session
/// projection of each event instead, the stream the `remote` role gives
/// the instance, with the engine's committed changes of its session as
/// `engine_changed` events (`engine_record`). One made with
/// [`EventWriter::recording`] writes the plain lines and those changes, the
/// stream a confined runtime gives its launcher; a plain writer writes none.
#[derive(Debug)]
pub struct EventWriter<W: Write> {
    out: W,
    projection: Option<SessionProjection>,
    records: bool,
    pub(crate) streamed: Streamed,
    pub(crate) lineage: Lineage,
}

impl<W: Write> EventWriter<W> {
    pub const fn new(out: W) -> Self {
        Self::made(out, None, false)
    }

    pub fn session(out: W) -> Self {
        Self::made(out, Some(SessionProjection::new()), true)
    }

    pub const fn recording(out: W) -> Self {
        Self::made(out, None, true)
    }

    const fn made(out: W, projection: Option<SessionProjection>, records: bool) -> Self {
        Self {
            out,
            projection,
            records,
            streamed: Streamed::new(),
            lineage: Lineage::new(),
        }
    }

    pub fn emit(&mut self, event: &RunEvent) -> io::Result<()> {
        let Some(projection) = self.projection.as_mut() else {
            let line = serde_json::to_vec(event).map_err(io::Error::other)?;
            return self.write_line(line);
        };
        for line in projection.project(event) {
            self.emit_line(&line)?;
        }
        Ok(())
    }

    pub const fn is_session(&self) -> bool {
        self.projection.is_some()
    }

    pub const fn records_changes(&self) -> bool {
        self.records
    }

    pub fn recover(&mut self, messages: &[MessageWithParts]) -> io::Result<()> {
        let Some(projection) = self.projection.as_mut() else {
            return Ok(());
        };
        for line in projection.recover(messages) {
            self.emit_line(&line)?;
        }
        Ok(())
    }

    // JSON: a line a confined runtime wrote, relayed by its launcher as it was.
    pub fn emit_relayed(&mut self, line: &serde_json::Value) -> io::Result<()> {
        let line = serde_json::to_vec(line).map_err(io::Error::other)?;
        self.write_line(line)
    }

    pub fn emit_line(&mut self, line: &RemoteRoleLine) -> io::Result<()> {
        let line = serde_json::to_vec(line).map_err(io::Error::other)?;
        self.write_line(line)
    }

    fn write_line(&mut self, mut line: Vec<u8>) -> io::Result<()> {
        line.push(b'\n');
        self.out.write_all(&line)?;
        self.out.flush()
    }

    pub fn into_inner(self) -> W {
        self.out
    }
}
