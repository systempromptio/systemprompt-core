-- Record, per server and event type, the highest seq retention has deleted.
--
-- seq is shared by every event type of every server, so the oldest row left
-- cannot say whether a subscriber of one type lost a row of that type. The
-- stream reads this mark instead. The table starts empty: an event deleted
-- before the upgrade does not report a truncated stream.

CREATE TABLE IF NOT EXISTS mcp_event_retention (
    server_name TEXT NOT NULL,
    name TEXT NOT NULL,
    purged_through BIGINT NOT NULL,
    PRIMARY KEY (server_name, name)
);
