-- The end of a rule's validity window. NULL is open-ended. A rule whose
-- window has closed decides nothing: the resolver's rule reads skip it, and
-- AccessControlRepository::delete_expired_rules removes it. Written in the
-- same transaction as the rule itself (RuleUpsert, RuleCorrection), so a
-- member never keeps the window in a side table of its own. New nullable
-- column, no rewrite; the partial index serves the expiry sweep.
ALTER TABLE access_control_rules ADD COLUMN IF NOT EXISTS valid_until TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS idx_access_control_rules_valid_until
    ON access_control_rules(valid_until) WHERE valid_until IS NOT NULL;
