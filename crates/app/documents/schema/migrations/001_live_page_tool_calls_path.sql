-- A live-page call's audit row records the hash of its input and the path
-- that admitted it, so a call that ran without an approval is told apart from
-- one that spent an approval. Both columns are nullable: rows written before
-- this migration, and calls refused before they ran, carry neither.
ALTER TABLE live_page_tool_calls ADD COLUMN IF NOT EXISTS input_hash TEXT;
ALTER TABLE live_page_tool_calls
    ADD COLUMN IF NOT EXISTS path TEXT CHECK (path IN ('read', 'approved'));
