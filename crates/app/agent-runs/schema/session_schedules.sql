-- A schedule is a stored prompt, agent, workspace and cron cadence that
-- starts a Remote session as its owner each time it fires. One row per
-- schedule, owned by one user. `cron` is NULL for a schedule that runs only
-- when its owner starts it, and otherwise matches wall-clock times in
-- `time_zone` (an IANA name), or in UTC when it is NULL. `model` is the model
-- each session it starts runs on, the agent's own when NULL. `pause_reason` is
-- NULL while the schedule fires, 'by_owner' when its owner paused it,
-- 'repeated_failure' when the instance paused it after `failures` consecutive
-- fires that started nothing, and 'agent_not_permitted' when a fire found its
-- owner may no longer run its agent. `next_fire_at` is the next instant of the
-- cadence, NULL while paused; the fire job advances it before it starts the
-- session, so an instant is fired once.
CREATE TABLE IF NOT EXISTS session_schedules (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    agent_name TEXT NOT NULL,
    prompt TEXT NOT NULL,
    workspace JSONB NOT NULL,
    cron TEXT,
    time_zone TEXT,
    model TEXT,
    pause_reason TEXT
        CHECK (pause_reason IN ('by_owner', 'repeated_failure', 'agent_not_permitted')),
    failures INTEGER NOT NULL DEFAULT 0,
    next_fire_at TIMESTAMPTZ,
    last_fired_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_session_schedules_owner
    ON session_schedules(user_id, created_at, id);
CREATE INDEX IF NOT EXISTS idx_session_schedules_due
    ON session_schedules(next_fire_at) WHERE pause_reason IS NULL;
