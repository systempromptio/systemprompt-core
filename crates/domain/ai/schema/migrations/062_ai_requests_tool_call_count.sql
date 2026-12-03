-- `tool_call_count` on ai_requests: a count per request of its
-- ai_request_tool_calls rows, kept by the statement triggers in
-- schema/ai_request_message_count.sql; this adds the column and backfills it.
-- The backfill touches only requests that have tool calls, walking their ids
-- in batches of 5000 along the (request_id, sequence_number) unique index, so
-- each UPDATE is bounded by its batch rather than by the size of ai_requests.
ALTER TABLE ai_requests ADD COLUMN IF NOT EXISTS tool_call_count INTEGER NOT NULL DEFAULT 0;

DO $$
DECLARE
    after_id VARCHAR(255) := '';
    batch VARCHAR(255)[];
BEGIN
    LOOP
        SELECT array_agg(request_id ORDER BY request_id) INTO batch
        FROM (
            SELECT DISTINCT request_id FROM ai_request_tool_calls
            WHERE request_id > after_id
            ORDER BY request_id
            LIMIT 5000
        ) ids;
        EXIT WHEN batch IS NULL;
        UPDATE ai_requests r SET tool_call_count = c.n
        FROM (
            SELECT request_id, count(*)::integer AS n FROM ai_request_tool_calls
            WHERE request_id = ANY(batch)
            GROUP BY request_id
        ) c
        WHERE c.request_id = r.id AND r.tool_call_count <> c.n;
        after_id := batch[array_length(batch, 1)];
    END LOOP;
END
$$;
