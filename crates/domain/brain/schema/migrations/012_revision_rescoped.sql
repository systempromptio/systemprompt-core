-- A fact's scope may be moved by its governor; the move is recorded as a
-- `rescoped` revision, so the change check admits it, and the revision
-- records the scope the fact left and the one it joined in four nullable
-- columns no other change fills. Adding them rewrites nothing. The
-- statements run in the migration's one transaction: the lock the first
-- takes is held until the validation has scanned the table, so writers to
-- brain_fact_revisions wait for the whole file. The figure below is the
-- whole file over 100000 rows of this table's shape on PostgreSQL 18.
-- @cost: rows=100000 measured=41ms triggers=live
ALTER TABLE brain_fact_revisions
    ADD COLUMN IF NOT EXISTS scope_from_level TEXT,
    ADD COLUMN IF NOT EXISTS scope_from_key TEXT,
    ADD COLUMN IF NOT EXISTS scope_to_level TEXT,
    ADD COLUMN IF NOT EXISTS scope_to_key TEXT;
ALTER TABLE brain_fact_revisions
    DROP CONSTRAINT IF EXISTS brain_fact_revisions_change_check;
ALTER TABLE brain_fact_revisions
    ADD CONSTRAINT brain_fact_revisions_change_check
    CHECK (change IN (
        'created', 'revised', 'merged', 'fields_edited', 'confirmed', 'disputed',
        'dispute_resolved', 'staled', 'superseded', 'retracted', 'pinned', 'unpinned',
        'review_due', 'expired', 'rescoped'
    )) NOT VALID;
ALTER TABLE brain_fact_revisions
    VALIDATE CONSTRAINT brain_fact_revisions_change_check;
