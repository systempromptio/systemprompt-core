-- The control downlink: commands for a running local session, each addressed
-- to exactly one device, the one the session record names: the foreign key is
-- (context_id, device_id) on session_records, so no row can address another
-- device. `seq` rises per device so a device that reconnects reads everything
-- after the last seq it acknowledged, and nothing twice. A command past
-- `expires_at` is never delivered. A client sends 'steer', 'cancel', 'answer',
-- 'permit' and 'desk';
-- 'decided' is written by the instance after the approval store recorded the
-- decision, and is the only kind with no sender when the decision was a
-- timeout. A steer's message id is unique within its session, since a client
-- retry sends it again under the same id. `delivered_at` is stamped when a
-- device's read first returns the command; a steer that expired unread is
-- moved to a new seq by that retry, so the device reads it once.
CREATE TABLE IF NOT EXISTS session_control_queue (
    device_id TEXT NOT NULL,
    seq BIGINT NOT NULL CHECK (seq >= 0),
    context_id TEXT NOT NULL,
    command_kind TEXT NOT NULL
        CHECK (command_kind IN ('steer', 'cancel', 'decided', 'answer', 'permit', 'desk')),
    command JSONB NOT NULL,
    sent_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    acknowledged_at TIMESTAMPTZ,
    delivered_at TIMESTAMPTZ,
    PRIMARY KEY (device_id, seq),
    FOREIGN KEY (context_id, device_id)
        REFERENCES session_records(context_id, device_id) ON DELETE CASCADE,
    CHECK (expires_at > created_at),
    CHECK (command_kind = 'decided' OR sent_by IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS idx_session_control_queue_session ON session_control_queue(context_id);
CREATE INDEX IF NOT EXISTS idx_session_control_queue_pending
    ON session_control_queue(device_id, seq) WHERE acknowledged_at IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uq_session_control_queue_steer
    ON session_control_queue(context_id, (command ->> 'message_id'))
    WHERE command_kind = 'steer';
