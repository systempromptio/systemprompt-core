-- @cost: rows=2000000 measured=0s triggers=live
-- Each gateway request stored its conversation's whole message history, so
-- storage grew with the square of the conversation length. From here on a
-- request stores only the messages after the longest prefix it shares with an
-- earlier request of the same user: history_request_id names that request,
-- history_len is how many of its messages are inherited, and message_chain_hash
-- is the running digest of the request's admitted messages that a later
-- request matches its own prefix against. Rows written before this migration
-- keep history_len = 0 and stand alone. Metadata-only column adds; no rewrite.
ALTER TABLE ai_requests
    ADD COLUMN IF NOT EXISTS history_request_id TEXT,
    ADD COLUMN IF NOT EXISTS history_len INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS message_chain_hash TEXT;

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
