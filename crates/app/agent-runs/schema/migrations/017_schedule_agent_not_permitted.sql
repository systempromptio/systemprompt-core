-- A schedule whose fire found its owner may no longer run its agent is paused
-- with pause_reason 'agent_not_permitted'.
-- Widened check, validated after it is added.
ALTER TABLE session_schedules
    DROP CONSTRAINT IF EXISTS session_schedules_pause_reason_check;
ALTER TABLE session_schedules
    ADD CONSTRAINT session_schedules_pause_reason_check
    CHECK (pause_reason IN ('by_owner', 'repeated_failure', 'agent_not_permitted')) NOT VALID;
ALTER TABLE session_schedules
    VALIDATE CONSTRAINT session_schedules_pause_reason_check;
