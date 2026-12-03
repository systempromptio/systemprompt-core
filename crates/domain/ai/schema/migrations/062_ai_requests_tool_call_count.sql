-- `tool_call_count` on ai_requests (schema/ai_request_message_count.sql). The
-- column is the base schema's text; the requests that held tool calls before
-- it existed are queued, keys only, for `refresh_ai_request_tool_call_count`,
-- which the `backfill_rollups` job drains. Tool calls written after this
-- migration are counted by the statement triggers.
ALTER TABLE ai_requests ADD COLUMN IF NOT EXISTS tool_call_count INTEGER NOT NULL DEFAULT 0;

INSERT INTO projection_backlog (projection, key)
SELECT DISTINCT 'ai_request_tool_call_count', request_id FROM ai_request_tool_calls
ON CONFLICT DO NOTHING;
