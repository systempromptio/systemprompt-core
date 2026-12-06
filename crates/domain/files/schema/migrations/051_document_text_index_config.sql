-- Each search index row records the text-search configuration its body was
-- built with (files.documents.search.textConfig). A search reads only the rows
-- built with the configured one, so changing the configuration never compares
-- a query against a vector built another way; document_text_reconfigure
-- rebuilds the other rows from their stored plain text. Every existing row was
-- built with 'simple', the only configuration used before this column, and
-- the constant default is a catalogue-only change.
-- @cost: rows=100000 measured=19ms triggers=live

ALTER TABLE document_text_index
    ADD COLUMN IF NOT EXISTS text_config TEXT NOT NULL DEFAULT 'simple';
