-- A schedule may have no cadence: it never fires on its own and runs only
-- when its owner starts it. Every existing row keeps its cron.
ALTER TABLE session_schedules ALTER COLUMN cron DROP NOT NULL;
