-- The session log: every event of a session in order, keyed (context_id, seq).
-- `seq` starts at 0 and rises by one, so a stream resumes after the last seq a
-- client saw, and an upload resent after a disconnect is idempotent on the
-- primary key. `event` is the AG-UI event as sent; `custom_name` is set for a
-- CUSTOM event and holds its session event name. New table.
CREATE TABLE IF NOT EXISTS session_events (
    context_id TEXT NOT NULL REFERENCES session_records(context_id) ON DELETE CASCADE,
    seq BIGINT NOT NULL CHECK (seq >= 0),
    turn INTEGER NOT NULL CHECK (turn >= 0),
    event_type TEXT NOT NULL,
    custom_name TEXT,
    event JSONB NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (context_id, seq)
);

CREATE INDEX IF NOT EXISTS idx_session_events_turn ON session_events(context_id, turn, seq);
