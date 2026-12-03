-- `message_count` and `tool_call_count` on ai_requests: counters maintained
-- per statement over ai_request_messages and ai_request_tool_calls, so a
-- reader never counts either child table.
--
-- `refresh_ai_request_tool_call_count(keys)` takes request ids and recounts
-- their tool calls, writing only rows whose count differs. It locks the
-- request rows before it counts, so a tool-call write whose trigger is in
-- flight is either in the count or added after it. Migration 062 queues every
-- request that held tool calls before the column existed and the
-- `backfill_rollups` job drains them; until then such a request reads 0.
CREATE OR REPLACE FUNCTION sp_ai_request_message_count() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        UPDATE ai_requests r SET message_count = r.message_count + c.n
        FROM (SELECT request_id, count(*)::integer AS n FROM new_rows GROUP BY request_id) c
        WHERE r.id = c.request_id;
    ELSE
        UPDATE ai_requests r SET message_count = GREATEST(r.message_count - c.n, 0)
        FROM (SELECT request_id, count(*)::integer AS n FROM old_rows GROUP BY request_id) c
        WHERE r.id = c.request_id;
    END IF;
    RETURN NULL;
END;
$$;
CREATE OR REPLACE TRIGGER message_count_insert AFTER INSERT ON ai_request_messages
REFERENCING NEW TABLE AS new_rows FOR EACH STATEMENT EXECUTE FUNCTION sp_ai_request_message_count();
CREATE OR REPLACE TRIGGER message_count_delete AFTER DELETE ON ai_request_messages
REFERENCING OLD TABLE AS old_rows FOR EACH STATEMENT EXECUTE FUNCTION sp_ai_request_message_count();
CREATE OR REPLACE FUNCTION sp_ai_request_tool_call_count() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        UPDATE ai_requests r SET tool_call_count = r.tool_call_count + c.n
        FROM (SELECT request_id, count(*)::integer AS n FROM new_rows GROUP BY request_id) c
        WHERE r.id = c.request_id;
    ELSE
        UPDATE ai_requests r SET tool_call_count = GREATEST(r.tool_call_count - c.n, 0)
        FROM (SELECT request_id, count(*)::integer AS n FROM old_rows GROUP BY request_id) c
        WHERE r.id = c.request_id;
    END IF;
    RETURN NULL;
END;
$$;
CREATE OR REPLACE TRIGGER tool_call_count_insert AFTER INSERT ON ai_request_tool_calls
REFERENCING NEW TABLE AS new_rows FOR EACH STATEMENT EXECUTE FUNCTION sp_ai_request_tool_call_count();
CREATE OR REPLACE TRIGGER tool_call_count_delete AFTER DELETE ON ai_request_tool_calls
REFERENCING OLD TABLE AS old_rows FOR EACH STATEMENT EXECUTE FUNCTION sp_ai_request_tool_call_count();

CREATE OR REPLACE FUNCTION refresh_ai_request_tool_call_count(keys TEXT[])
RETURNS BIGINT LANGUAGE plpgsql AS $$
DECLARE written BIGINT;
BEGIN
    PERFORM 1 FROM ai_requests WHERE id = ANY(keys) ORDER BY id FOR UPDATE;
    WITH counted AS (
        SELECT r.id, (SELECT count(*)::integer FROM ai_request_tool_calls t WHERE t.request_id = r.id) AS n
        FROM ai_requests r
        WHERE r.id = ANY(keys)
    ), stamped AS (
        UPDATE ai_requests r SET tool_call_count = c.n
        FROM counted c
        WHERE r.id = c.id AND r.tool_call_count <> c.n
        RETURNING 1
    )
    SELECT COUNT(*) INTO written FROM stamped;
    RETURN written;
END $$;
