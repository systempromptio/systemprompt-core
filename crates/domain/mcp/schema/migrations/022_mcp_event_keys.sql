-- Give every published event the key its publisher names it by.
--
-- A publisher that retries (a webhook delivered twice, two polls that overlap)
-- must yield one event, so (server_name, name, event_key) is unique and a
-- repeated publish returns the stored row. Rows published before the column
-- existed take their event id as the key, which is unique already.

ALTER TABLE mcp_events ADD COLUMN IF NOT EXISTS event_key TEXT;

UPDATE mcp_events SET event_key = event_id WHERE event_key IS NULL;

ALTER TABLE mcp_events ALTER COLUMN event_key SET NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_mcp_events_key
    ON mcp_events (server_name, name, event_key);
