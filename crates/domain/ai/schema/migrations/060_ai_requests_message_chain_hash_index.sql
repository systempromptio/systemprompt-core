-- @no-transaction
-- @cost: rows=2000000 measured=20s triggers=live
-- Admission finds a request's predecessor by its prefix digests.
--
-- Why: built CONCURRENTLY so gateway admission keeps writing ai_requests while
-- it builds, which is only legal outside a transaction. A build interrupted
-- part-way leaves an invalid index, so a replay drops it first.
DROP INDEX CONCURRENTLY IF EXISTS idx_ai_requests_message_chain_hash;
CREATE INDEX CONCURRENTLY idx_ai_requests_message_chain_hash
    ON ai_requests(message_chain_hash)
    WHERE message_chain_hash IS NOT NULL;
