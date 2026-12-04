-- @supersedes-checksum: ce1dbd7cc28935f8
-- @supersedes-checksum: b7bf1a28a482059a
-- @supersedes-checksum: ce13ac230d2ce4f7
-- `tool_call_count` on ai_requests (schema/ai_request_message_count.sql). The
-- column is the base schema's text; the requests that held tool calls before
-- it existed are queued, keys only, for `refresh_ai_request_tool_call_count`,
-- which the `backfill_rollups` job drains. Tool calls written after this
-- migration are counted by the statement triggers. A database that ran one of
-- the three superseded texts holds the column and its counts, or their queue.
ALTER TABLE ai_requests ADD COLUMN IF NOT EXISTS tool_call_count INTEGER NOT NULL DEFAULT 0;

INSERT INTO projection_backlog (projection, key)
SELECT DISTINCT 'ai_request_tool_call_count', request_id FROM ai_request_tool_calls
ON CONFLICT DO NOTHING;
