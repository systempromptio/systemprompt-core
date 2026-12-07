-- A recall receipt names who asked for it: `actor_kind` is `human` when a
-- person made the gateway request and `agent` when an agent did, and
-- `agent` holds that agent's name (NULL for a person). The usage reads group
-- recalls by agent from these two columns. A NOT NULL column with a constant
-- default and a nullable column with none are catalogue changes only; no row
-- is rewritten, and rows recorded before the file read as a person's.
-- @cost: rows=0 measured=0.0s triggers=live

ALTER TABLE brain_recalls
    ADD COLUMN IF NOT EXISTS actor_kind TEXT NOT NULL DEFAULT 'human',
    ADD COLUMN IF NOT EXISTS agent TEXT;
