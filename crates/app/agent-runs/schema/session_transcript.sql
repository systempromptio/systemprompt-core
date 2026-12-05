-- The transcript: the messages of a session with first-class parts (text,
-- reasoning, tool call, tool result), rebuilt from the log and sent as the
-- messages snapshot when a client opens a session. Ordered by (turn, position).
-- `part` is the raw part, tool-call arguments verbatim, and is read only by the
-- instance; `client_part` is the same part with tool-call arguments replaced by
-- the audit redaction, and is the only one a client is served. An owner
-- message's id is unique within its session, since a client retry sends it
-- again under the same id.
CREATE TABLE IF NOT EXISTS session_transcript (
    context_id TEXT NOT NULL REFERENCES session_records(context_id) ON DELETE CASCADE,
    turn INTEGER NOT NULL CHECK (turn >= 0),
    position INTEGER NOT NULL CHECK (position >= 0),
    message_id TEXT NOT NULL,
    role TEXT NOT NULL
        CHECK (role IN ('user', 'assistant', 'system', 'tool')),
    part_kind TEXT NOT NULL
        CHECK (part_kind IN ('text', 'reasoning', 'tool_call', 'tool_result')),
    call_id TEXT,
    part JSONB NOT NULL,
    client_part JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (context_id, turn, position),
    CHECK ((part_kind IN ('tool_call', 'tool_result')) = (call_id IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS idx_session_transcript_call
    ON session_transcript(context_id, call_id) WHERE call_id IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uq_session_transcript_user_message
    ON session_transcript(context_id, message_id) WHERE role = 'user';
