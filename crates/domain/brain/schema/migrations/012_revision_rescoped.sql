-- A fact's scope may be moved by its governor; the move is recorded as a
-- `rescoped` revision, so the change check admits it. The rebuilt check is
-- added NOT VALID and validated in a second statement, so the table is
-- scanned without the lock that blocks writes.
-- @cost: rows=100000 measured=100ms triggers=live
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
