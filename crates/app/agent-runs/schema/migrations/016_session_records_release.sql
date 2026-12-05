-- A Remote session whose turn ended is 'released': its role has exited and
-- its state is kept on the node that ran it, which `node_id` names, until the
-- next message re-launches it there. `released_at` is when its last turn was
-- released, the clock its retention runs on; a rename or an archive does not
-- move it. A Remote session a schedule started has
-- provenance 'schedule' and names that schedule in `schedule_id`; the id is a
-- record of where the session came from and outlives the schedule. The
-- partial index serves the retention sweeps of released sessions.
-- New nullable columns and widened checks, validated after they are added.
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS node_id TEXT;
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS schedule_id TEXT;
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS released_at TIMESTAMPTZ;
ALTER TABLE session_records
    DROP CONSTRAINT IF EXISTS session_records_state_check;
ALTER TABLE session_records
    ADD CONSTRAINT session_records_state_check
    CHECK (state IN ('running', 'awaiting_approval', 'idle', 'offline', 'completed', 'failed', 'cancelled', 'released')) NOT VALID;
ALTER TABLE session_records
    VALIDATE CONSTRAINT session_records_state_check;
ALTER TABLE session_records
    DROP CONSTRAINT IF EXISTS session_records_provenance_check;
ALTER TABLE session_records
    ADD CONSTRAINT session_records_provenance_check
    CHECK (provenance IN ('instance', 'device', 'schedule')) NOT VALID;
ALTER TABLE session_records
    VALIDATE CONSTRAINT session_records_provenance_check;
ALTER TABLE session_records
    DROP CONSTRAINT IF EXISTS session_records_schedule_check;
ALTER TABLE session_records
    ADD CONSTRAINT session_records_schedule_check
    CHECK ((provenance = 'schedule') = (schedule_id IS NOT NULL)) NOT VALID;
ALTER TABLE session_records
    VALIDATE CONSTRAINT session_records_schedule_check;
CREATE INDEX IF NOT EXISTS idx_session_records_released
    ON session_records(node_id, released_at) WHERE state = 'released';
