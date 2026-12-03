-- A live page's manifest: the capabilities declared for an HTML document
-- (`{mcp: {servers: [{server, tools}]}, artifact, user}`) and the runtime
-- contract they were declared against. One row per document; a new
-- declaration replaces it whole. No foreign keys: a document's live-page
-- rows go with it through the broker's own checks, never through cascades
-- on the document store's tables.
CREATE TABLE IF NOT EXISTS live_page_manifests (
    document_id UUID PRIMARY KEY,
    capabilities JSONB NOT NULL,
    contract_version TEXT NOT NULL CHECK (length(contract_version) > 0),
    declared_by TEXT NOT NULL,
    declared_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
