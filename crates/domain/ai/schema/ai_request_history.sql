-- A request stores only the messages it added to its conversation: rows at
-- sequence_number >= history_len. The earlier messages are the history of the
-- request named by history_request_id. ai_request_history() rebuilds a
-- request's full message list by walking that chain, returning each row under
-- the requested id.
CREATE OR REPLACE FUNCTION ai_request_history(p_request_id TEXT)
RETURNS TABLE (
    id TEXT,
    request_id TEXT,
    role TEXT,
    content TEXT,
    sequence_number INTEGER,
    name VARCHAR(255),
    tool_call_id VARCHAR(255),
    created_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ
)
LANGUAGE plpgsql STABLE AS $$
BEGIN
    RETURN QUERY
    WITH RECURSIVE chain(owner_id, upto, floor_seq, next_id, depth) AS (
        SELECT r.id, NULL::integer, r.history_len, r.history_request_id, 0
        FROM ai_requests r
        WHERE r.id = p_request_id
        UNION ALL
        SELECT r.id, c.floor_seq, r.history_len, r.history_request_id, c.depth + 1
        FROM chain c
        JOIN ai_requests r ON r.id = c.next_id
        WHERE c.floor_seq > 0 AND c.depth < 100000
    )
    SELECT m.id, p_request_id, m.role, m.content, m.sequence_number, m.name,
           m.tool_call_id, m.created_at, m.updated_at
    FROM chain c
    JOIN ai_request_messages m ON m.request_id = c.owner_id
    WHERE m.sequence_number >= c.floor_seq
      AND (c.upto IS NULL OR m.sequence_number < c.upto)
    ORDER BY m.sequence_number;
END;
$$;
