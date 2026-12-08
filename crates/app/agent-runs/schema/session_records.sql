-- A session is a context with a mode. One row per session, in every mode:
-- the instance is the record. `provenance` is 'instance' for a Remote session
-- the instance witnessed, 'schedule' for one a schedule started (`schedule_id`
-- names it, and outlives it) and 'device' for a local session a device
-- reported, in which case `device_id` names the one device that may publish
-- to it and receive its control. The mode never changes inside a session. The pair
-- (context_id, device_id) is unique so the control queue can name the
-- session's own device by foreign key and no other. `device_seen_at` is when
-- the device was last heard from (an upload or a control read), so a live
-- session whose device has gone quiet is shown offline. `title` is the name
-- its owner gave it, NULL while it is named after its context or its agent.
-- `archived_at` is when its owner archived it, NULL while it is listed.
-- A Remote session whose turn ended is 'released': no role runs it, its state
-- is kept on the node `node_id` names, and the next message re-launches it.
-- `released_at` is when its last turn was released; its retention runs from
-- then. `model` is the model a Remote session's start chose, which every
-- re-launch runs on again, NULL for the agent's own; `effort` is the
-- reasoning effort level it chose, NULL for the session's own.
-- `parent_context_id` names the session whose sub-task started this one,
-- NULL for a session of its own: a child is read through its parent, is not
-- listed, and takes no control.
CREATE TABLE IF NOT EXISTS session_records (
    context_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    agent_name TEXT NOT NULL,
    mode TEXT NOT NULL
        CHECK (mode IN ('unrestricted', 'sandboxed', 'remote')),
    provenance TEXT NOT NULL
        CHECK (provenance IN ('instance', 'device', 'schedule')),
    device_id TEXT,
    isolation TEXT
        CHECK (isolation IN ('sandbox', 'container', 'micro_vm')),
    workspace JSONB NOT NULL DEFAULT '{"kind": "none"}',
    state TEXT NOT NULL DEFAULT 'idle'
        CHECK (state IN ('running', 'awaiting_approval', 'idle', 'offline', 'completed', 'failed', 'cancelled', 'released')),
    acknowledged_seq BIGINT,
    device_seen_at TIMESTAMPTZ,
    title TEXT,
    archived_at TIMESTAMPTZ,
    node_id TEXT,
    schedule_id TEXT,
    released_at TIMESTAMPTZ,
    model TEXT,
    effort TEXT,
    parent_context_id TEXT REFERENCES session_records(context_id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK ((provenance = 'device') = (device_id IS NOT NULL)),
    CHECK ((provenance = 'device') = (mode IN ('unrestricted', 'sandboxed'))),
    CHECK ((mode = 'remote') = (isolation IS NOT NULL)),
    CONSTRAINT session_records_schedule_check
        CHECK ((provenance = 'schedule') = (schedule_id IS NOT NULL)),
    CONSTRAINT session_records_context_device_key UNIQUE (context_id, device_id)
);

CREATE INDEX IF NOT EXISTS idx_session_records_owner
    ON session_records(user_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_session_records_device
    ON session_records(device_id) WHERE device_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_session_records_parent
    ON session_records(parent_context_id) WHERE parent_context_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_session_records_released
    ON session_records(node_id, released_at) WHERE state = 'released';
