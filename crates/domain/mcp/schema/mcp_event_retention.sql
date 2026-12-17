CREATE TABLE IF NOT EXISTS mcp_event_retention (
    server_name TEXT NOT NULL,
    name TEXT NOT NULL,
    purged_through BIGINT NOT NULL,
    PRIMARY KEY (server_name, name)
);
