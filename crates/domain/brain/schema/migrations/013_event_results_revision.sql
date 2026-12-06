-- @no-transaction
-- @cost: rows=100000 measured=51ms triggers=live
-- brain_event_results.revision_id names the revision a claimed
-- document.revision.landed event carries, so the capture ledger answers which
-- landed revisions the pipeline has read without reading the outbox. The
-- column is nullable with no default, so the add is a catalog change and no
-- row is rewritten; rows claimed before it keep NULL. The partial index is
-- built CONCURRENTLY, so the file runs outside a transaction and writers are
-- not blocked. An interrupted concurrent build leaves an INVALID index that
-- IF NOT EXISTS would keep, so the DO block drops an invalid one first; every
-- statement is idempotent, so an interrupted run replays.
ALTER TABLE brain_event_results ADD COLUMN IF NOT EXISTS revision_id TEXT;
DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_index i
        JOIN pg_class c ON c.oid = i.indexrelid
        WHERE c.relname = 'idx_brain_event_results_revision' AND NOT i.indisvalid
    ) THEN
        DROP INDEX idx_brain_event_results_revision;
    END IF;
END
$$;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_brain_event_results_revision
    ON brain_event_results (revision_id) WHERE revision_id IS NOT NULL;
