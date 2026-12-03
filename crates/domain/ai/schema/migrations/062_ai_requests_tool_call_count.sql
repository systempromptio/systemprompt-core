-- `tool_call_count` on ai_requests: a count per request of its
-- ai_request_tool_calls rows, kept by the statement triggers in
-- schema/ai_request_message_count.sql; this adds the column and backfills it.
ALTER TABLE ai_requests ADD COLUMN IF NOT EXISTS tool_call_count INTEGER NOT NULL DEFAULT 0;
UPDATE ai_requests r SET tool_call_count = c.n
FROM (SELECT request_id, count(*)::integer AS n FROM ai_request_tool_calls GROUP BY request_id) c
WHERE c.request_id = r.id AND r.tool_call_count <> c.n;
