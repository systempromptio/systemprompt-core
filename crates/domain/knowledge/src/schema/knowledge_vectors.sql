-- Turns the vector arm of the index on where pgvector can be had: creates
-- the extension when the role may, then adds the embedding column and its
-- HNSW index. Returns false, changing nothing, when it cannot; the index job
-- and the search then report vectors unavailable.
CREATE OR REPLACE FUNCTION knowledge_enable_vectors() RETURNS boolean AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'vector') THEN
        IF NOT EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'vector') THEN
            RETURN false;
        END IF;
        BEGIN
            EXECUTE 'CREATE EXTENSION IF NOT EXISTS vector';
        EXCEPTION WHEN insufficient_privilege OR feature_not_supported OR undefined_file THEN
            RETURN false;
        END;
    END IF;
    EXECUTE 'ALTER TABLE knowledge_chunks ADD COLUMN IF NOT EXISTS embedding vector(1536)';
    EXECUTE 'CREATE INDEX IF NOT EXISTS idx_knowledge_chunks_embedding '
            'ON knowledge_chunks USING hnsw (embedding vector_cosine_ops)';
    RETURN true;
END
$$ LANGUAGE plpgsql;
