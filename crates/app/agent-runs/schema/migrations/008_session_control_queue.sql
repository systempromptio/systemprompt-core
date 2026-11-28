-- The control downlink: commands for a running local session, each addressed
-- to exactly one device. `seq` rises per device so a device that reconnects
-- reads everything after the last seq it acknowledged, and nothing twice. A
-- command past `expires_at` is never delivered. New table.
CREATE TABLE IF NOT EXISTS session_control_queue (
    device_id TEXT NOT NULL,
    seq BIGINT NOT NULL CHECK (seq >= 0),
    context_id TEXT NOT NULL REFERENCES session_records(context_id) ON DELETE CASCADE,
    command_kind TEXT NOT NULL
        CHECK (command_kind IN ('approve', 'deny', 'steer', 'cancel')),
    command JSONB NOT NULL,
    sent_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    acknowledged_at TIMESTAMPTZ,
    PRIMARY KEY (device_id, seq),
    CHECK (expires_at > created_at)
);

CREATE INDEX IF NOT EXISTS idx_session_control_queue_session ON session_control_queue(context_id);
CREATE INDEX IF NOT EXISTS idx_session_control_queue_pending
    ON session_control_queue(device_id, seq) WHERE acknowledged_at IS NULL;
