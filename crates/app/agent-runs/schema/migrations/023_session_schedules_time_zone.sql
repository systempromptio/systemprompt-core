-- A schedule's cron may be read in an IANA time zone; NULL keeps UTC, which
-- is how every schedule made before the column existed fires.
ALTER TABLE session_schedules ADD COLUMN IF NOT EXISTS time_zone TEXT;
