-- A run records the workspace it ran in, set once the run is prepared, and
-- when its origin's after_run hook settled, success or failure. New columns.
ALTER TABLE agent_runs ADD COLUMN IF NOT EXISTS workspace_path TEXT;
ALTER TABLE agent_runs ADD COLUMN IF NOT EXISTS after_hook_at TIMESTAMPTZ;
