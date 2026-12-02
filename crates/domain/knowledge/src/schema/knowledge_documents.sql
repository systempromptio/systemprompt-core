-- The document tree of a space. A parent always belongs to the same space
-- (the composite foreign key). Trashing stamps `trashed_at` on a document and
-- its whole subtree. `rag_mode` forces a document in or out of the retrieval
-- index; `default` leaves it to `knowledge_rag_rules`. With `inherit_access`
-- off a document takes no access from its parent or its space.
CREATE TABLE IF NOT EXISTS knowledge_documents (
    id             TEXT PRIMARY KEY,
    space_id       TEXT NOT NULL REFERENCES knowledge_spaces(id) ON DELETE CASCADE,
    parent_id      TEXT,
    position       INTEGER NOT NULL DEFAULT 0,
    slug           TEXT NOT NULL CHECK (slug ~ '^[a-z0-9][a-z0-9-]{0,127}$'),
    icon           TEXT CHECK (icon IS NULL OR length(icon) BETWEEN 1 AND 64),
    rag_mode       TEXT NOT NULL DEFAULT 'default' CHECK (rag_mode IN ('default', 'always', 'never')),
    inherit_access BOOLEAN NOT NULL DEFAULT true,
    created_by     TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    trashed_at     TIMESTAMPTZ,
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, parent_id) REFERENCES knowledge_documents(space_id, id) ON DELETE CASCADE,
    CHECK (parent_id IS NULL OR parent_id <> id)
);

CREATE INDEX IF NOT EXISTS idx_knowledge_documents_parent
    ON knowledge_documents(space_id, parent_id, position);

CREATE UNIQUE INDEX IF NOT EXISTS idx_knowledge_documents_sibling_slug
    ON knowledge_documents(space_id, COALESCE(parent_id, ''), slug) WHERE trashed_at IS NULL;
