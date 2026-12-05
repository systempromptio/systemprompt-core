-- A device's read stamps each control command it returns, so a steer that
-- expired before any read returned it can be queued again under its message
-- id. A command queued before the stamp existed is taken as read.
ALTER TABLE session_control_queue ADD COLUMN IF NOT EXISTS delivered_at TIMESTAMPTZ;

UPDATE session_control_queue SET delivered_at = created_at WHERE delivered_at IS NULL;
