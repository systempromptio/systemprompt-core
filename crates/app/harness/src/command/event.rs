//! The event stream of a headless run: one JSON object per line.
//!
//! Every line carries a `type`. `started` opens the stream and `finished`
//! closes it with the exit status; between them are the store's committed
//! writes (`session`, `message`, `part`, `todos` and the two removals), the
//! engine's run status, every permission request and question with the answer
//! the run gave, session errors, `lagged` when a feed dropped events, and
//! `relaunched` when a sandboxed run's launcher started its runtime again
//! with a wider policy, and `desk_requested` / `desk_withdrawn` when a chat
//! tool put a request on the desk or took it back, and `artifact` when the
//! store wrote an artifact's version, body included.
//! A `part` line carries a part as committed; a `part_delta` line carries
//! one streamed text delta with the byte length its part's text reached.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{self, Write};
use std::path::PathBuf;

use serde::Serialize;
use systemprompt_engine::run::{EngineEvent, ErrorKind, PermissionAsk, Reply, RunStatus};
use systemprompt_engine::store::{Change, MessageId, PartId, SessionId};
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::session::run::QuestionAsk;
use systemprompt_models::session::{Artifact, Message, MessageWithParts, Part, Session, Todo};
use systemprompt_models::sessions::RemoteRoleLine;
use systemprompt_routines::model::{ChatRequest, ChatRequestId};

use crate::command::engine_record::Streamed;
use crate::command::exit::ExitStatus;
use crate::command::permission::{AnswerSource, PermissionMode, QuestionAnswers, UnusedAnswers};
use crate::command::session::SessionProjection;

/// Which feed dropped events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Feed {
    Store,
    Engine,
}

/// One line of a headless run's event stream.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RunEvent {
    Started {
        session_id: SessionId,
        directory: PathBuf,
        permission_mode: PermissionMode,
        product: String,
        version: String,
    },
    Session {
        session: Box<Session>,
    },
    Status {
        session_id: SessionId,
        status: RunStatus,
    },
    Message {
        message: Box<Message>,
    },
    MessageRemoved {
        session_id: SessionId,
        message_id: MessageId,
    },
    Part {
        part: Box<Part>,
    },
    PartDelta {
        session_id: SessionId,
        message_id: MessageId,
        part_id: PartId,
        delta: String,
        len: usize,
    },
    PartRemoved {
        session_id: SessionId,
        message_id: MessageId,
        part_id: PartId,
    },
    Todos {
        session_id: SessionId,
        todos: Vec<Todo>,
    },
    Artifact {
        artifact: Box<Artifact>,
    },
    PermissionAsked {
        ask: Box<PermissionAsk>,
    },
    PermissionReplied {
        id: PermissionId,
        session_id: SessionId,
        reply: Reply,
        source: AnswerSource,
    },
    QuestionAsked {
        ask: QuestionAsk,
    },
    QuestionAnswered {
        id: QuestionId,
        session_id: SessionId,
        answers: QuestionAnswers,
        source: AnswerSource,
    },
    Error {
        session_id: SessionId,
        kind: ErrorKind,
        message: String,
    },
    Lagged {
        feed: Feed,
        missed: u64,
    },
    Relaunched {
        session_id: Option<SessionId>,
        granted: usize,
    },
    DeskRequested {
        request: Box<ChatRequest>,
    },
    DeskWithdrawn {
        id: ChatRequestId,
    },
    Finished {
        session_id: Option<SessionId>,
        outcome: ExitStatus,
        exit_code: u8,
        message: Option<String>,
        unused_answers: UnusedAnswers,
    },
}

impl RunEvent {
    pub fn of_change(change: Change) -> Option<Self> {
        match change {
            Change::SessionCreated(session) | Change::SessionUpdated(session) => {
                Some(Self::Session { session })
            },
            Change::MessageUpdated(message) => Some(Self::Message {
                message: Box::new(message),
            }),
            Change::MessageRemoved {
                session_id,
                message_id,
            } => Some(Self::MessageRemoved {
                session_id,
                message_id,
            }),
            Change::PartUpdated(part) => Some(Self::Part {
                part: Box::new(part),
            }),
            Change::PartRemoved {
                session_id,
                message_id,
                part_id,
            } => Some(Self::PartRemoved {
                session_id,
                message_id,
                part_id,
            }),
            Change::PartDelta {
                session_id,
                message_id,
                part_id,
                delta,
                len,
            } => Some(Self::PartDelta {
                session_id,
                message_id,
                part_id,
                delta,
                len,
            }),
            Change::TodosUpdated { session_id, todos } => Some(Self::Todos { session_id, todos }),
            Change::ArtifactUpdated(artifact) => Some(Self::Artifact {
                artifact: Box::new(artifact),
            }),
            Change::ProjectUpdated(_)
            | Change::ProjectDeleted { .. }
            | Change::SessionDeleted { .. }
            | Change::ArtifactRemoved { .. } => None,
        }
    }

    pub fn of_engine(event: EngineEvent) -> Option<Self> {
        match event {
            EngineEvent::Status { session, status } => Some(Self::Status {
                session_id: session,
                status,
            }),
            EngineEvent::PermissionAsked(ask) => Some(Self::PermissionAsked { ask }),
            EngineEvent::QuestionAsked(ask) => Some(Self::QuestionAsked { ask }),
            EngineEvent::SessionError { session, error } => Some(Self::Error {
                session_id: session,
                kind: error.kind,
                message: error.message,
            }),
            EngineEvent::PermissionResolved { .. }
            | EngineEvent::QuestionResolved { .. }
            | EngineEvent::McpChanged { .. }
            | EngineEvent::ModelsChanged => None,
        }
    }

    pub fn encode(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

/// Writes events as JSON lines, flushing after each so a reader sees a line as
/// soon as it is written.
///
/// A writer made with [`EventWriter::session`] writes the session
/// projection of each event instead, the stream the `remote` role gives
/// the instance, with the engine's committed changes of its session as
/// `engine_changed` events (`engine_record`); a plain writer writes none.
#[derive(Debug)]
pub struct EventWriter<W: Write> {
    out: W,
    projection: Option<SessionProjection>,
    pub(crate) streamed: Streamed,
}

impl<W: Write> EventWriter<W> {
    pub const fn new(out: W) -> Self {
        Self {
            out,
            projection: None,
            streamed: Streamed::new(),
        }
    }

    pub fn session(out: W) -> Self {
        Self {
            out,
            projection: Some(SessionProjection::new()),
            streamed: Streamed::new(),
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
