-- A schedule may name the model each session it starts runs on; NULL keeps
-- the agent's own, which is how every schedule made before the column
-- existed starts its sessions.
ALTER TABLE session_schedules ADD COLUMN IF NOT EXISTS model TEXT;
