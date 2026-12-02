-- A knowledge space. `langs` are the languages its documents may be written
-- in; `property_schema` declares the typed properties every variant of the
-- space may carry (checked on write). `created_by` manages every document of
-- the space, as administrators do, whatever the grants say.
CREATE TABLE IF NOT EXISTS knowledge_spaces (
    id              TEXT PRIMARY KEY,
    slug            TEXT NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9][a-z0-9-]{0,63}$'),
    name            TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    default_lang    TEXT NOT NULL,
    langs           TEXT[] NOT NULL,
    property_schema JSONB NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(property_schema) = 'array'),
    created_by      TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (default_lang = ANY(langs))
);
