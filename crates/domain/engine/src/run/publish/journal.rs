//! [`Journal`]: the local buffer of a session's log until the instance
//! acknowledges it.
//!
//! Two files per session in the journal directory, named by its context id:
//! `<id>.jsonl`, one [`SessionEvent`] per line in log order, and `<id>.ack`,
//! the last [`PublishAck`] the instance gave. [`Journal::pending_in`] reads
//! what is unacknowledged without opening the journal, for a device loading
//! a session from its record and this tail. Events at or below the
//! acknowledged cursor are trimmed, so the journal holds only what the
//! instance has not confirmed. A line cut short by a crash mid-write is the
//! last one and is dropped when the journal is opened; the acknowledgement is
//! written before the trim, so a crash between the two trims on the next open.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{PublishAck, SessionCursor, SessionEvent, TurnIndex};
use tokio::fs;
use tokio::io::AsyncWriteExt;

use super::error::PublishError;

const EVENTS_EXTENSION: &str = "jsonl";
const ACK_EXTENSION: &str = "ack";
const STAGING_SUFFIX: &str = ".staging";

#[derive(Debug)]
pub struct Journal {
    context_id: ContextId,
    events_path: PathBuf,
    ack_path: PathBuf,
    pending: Vec<SessionEvent>,
    acknowledged: Option<SessionCursor>,
    next: SessionCursor,
}

impl Journal {
    pub async fn open(dir: &Path, context_id: ContextId) -> Result<Self, PublishError> {
        fs::create_dir_all(dir).await?;
        let (events_path, ack_path) = paths(dir, &context_id);
        let read = read_pending(&events_path, &ack_path).await?;
        let journal = Self {
            context_id,
            events_path,
            ack_path,
            pending: read.pending,
            acknowledged: read.acknowledged,
            next: read.next,
        };
        if read.torn {
            journal.rewrite().await?;
        }
        Ok(journal)
    }

    // Why: The events of a session's journal the instance has not acknowledged,
    // read without opening it: nothing is written, so a publisher appending to
    // it meanwhile is undisturbed, and a line it is still writing is left out.
    pub async fn pending_in(
        dir: &Path,
        context_id: &ContextId,
    ) -> Result<Vec<SessionEvent>, PublishError> {
        let (events_path, ack_path) = paths(dir, context_id);
        Ok(read_pending(&events_path, &ack_path).await?.pending)
    }

    #[must_use]
    pub const fn context_id(&self) -> &ContextId {
        &self.context_id
    }

    #[must_use]
    pub fn pending(&self) -> &[SessionEvent] {
        &self.pending
    }

    #[must_use]
    pub const fn acknowledged(&self) -> Option<SessionCursor> {
        self.acknowledged
    }

    #[must_use]
    pub const fn next_cursor(&self) -> SessionCursor {
        self.next
    }

    pub async fn append(
        &mut self,
        turn: TurnIndex,
        event: AgUiEvent,
    ) -> Result<SessionCursor, PublishError> {
        let entry = SessionEvent {
            seq: self.next,
            turn,
            event,
        };
        let mut line = serde_json::to_vec(&entry)?;
        line.push(b'\n');
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.events_path)
            .await?;
        file.write_all(&line).await?;
        file.sync_data().await?;
        let seq = entry.seq;
        self.next = seq.next();
        self.pending.push(entry);
        Ok(seq)
    }

    pub async fn acknowledge(&mut self, ack: PublishAck) -> Result<bool, PublishError> {
        let Some(through) = ack.acknowledged else {
            return Ok(false);
        };
        if self.acknowledged.is_some_and(|held| held >= through) {
            return Ok(false);
        }
        write_atomically(&self.ack_path, &serde_json::to_vec(&ack)?).await?;
        self.acknowledged = Some(through);
        self.pending.retain(|event| event.seq > through);
        if self.next <= through {
            self.next = through.next();
        }
        self.rewrite().await?;
        Ok(true)
    }

    async fn rewrite(&self) -> Result<(), PublishError> {
        let mut body = Vec::new();
        for event in &self.pending {
            body.extend(serde_json::to_vec(event)?);
            body.push(b'\n');
        }
        write_atomically(&self.events_path, &body).await
    }
}

fn paths(dir: &Path, context_id: &ContextId) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("{}.{EVENTS_EXTENSION}", context_id.as_str())),
        dir.join(format!("{}.{ACK_EXTENSION}", context_id.as_str())),
    )
}

struct Read {
    pending: Vec<SessionEvent>,
    acknowledged: Option<SessionCursor>,
    next: SessionCursor,
    torn: bool,
}

async fn read_pending(events_path: &Path, ack_path: &Path) -> Result<Read, PublishError> {
    let acknowledged = read_ack(ack_path).await?.acknowledged;
    let (lines, torn) = read_lines(events_path).await?;
    let mut pending = Vec::with_capacity(lines.len());
    let mut next = acknowledged.map_or(SessionCursor(0), SessionCursor::next);
    for line in lines {
        let event: SessionEvent = serde_json::from_str(&line)?;
        if acknowledged.is_some_and(|ack| event.seq <= ack) {
            continue;
        }
        if event.seq != next {
            return Err(PublishError::OutOfOrder {
                path: events_path.to_path_buf(),
                expected: next.0,
                found: event.seq.0,
            });
        }
        next = event.seq.next();
        pending.push(event);
    }
    Ok(Read {
        pending,
        acknowledged,
        next,
        torn,
    })
}

async fn read_ack(path: &Path) -> Result<PublishAck, PublishError> {
    match fs::read(path).await {
        Ok(raw) => Ok(serde_json::from_slice(&raw)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(PublishAck { acknowledged: None })
        },
        Err(error) => Err(error.into()),
    }
}

async fn read_lines(path: &Path) -> Result<(Vec<String>, bool), PublishError> {
    let raw = match fs::read_to_string(path).await {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let torn = !raw.is_empty() && !raw.ends_with('\n');
    let mut lines: Vec<String> = raw.split('\n').map(str::to_owned).collect();
    lines.pop();
    lines.retain(|line| !line.is_empty());
    Ok((lines, torn))
}

async fn write_atomically(path: &Path, body: &[u8]) -> Result<(), PublishError> {
    let mut staging = path.as_os_str().to_owned();
    staging.push(STAGING_SUFFIX);
    let staging = PathBuf::from(staging);
    let mut file = fs::File::create(&staging).await?;
    file.write_all(body).await?;
    file.sync_all().await?;
    drop(file);
    fs::rename(&staging, path).await?;
    Ok(())
}
