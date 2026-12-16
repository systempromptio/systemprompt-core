-- The `system` trace id is the sentinel for a row that belongs to no trace.
-- Its one definition is `TraceId::system()` in
-- crates/shared/identifiers/src/trace.rs; the logging crate's trigger
-- (logging migration 013) skips the same string. The shared ledger trigger
-- body now never queues it either (schema/trace_facts.sql, which this
-- repeats), so an AI request, tool call or agent task carrying it no longer
-- makes the rollup re-aggregate every sentinel row.
CREATE OR REPLACE FUNCTION queue_trace_facts_rows()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE keys TEXT[];
BEGIN
    IF TG_OP = 'INSERT' THEN
        keys := ARRAY(SELECT DISTINCT n.trace_id::text FROM new_rows n
                      WHERE n.trace_id IS NOT NULL AND n.trace_id <> '' AND n.trace_id <> 'system');
    ELSIF TG_OP = 'DELETE' THEN
        keys := ARRAY(SELECT DISTINCT o.trace_id::text FROM old_rows o
                      WHERE o.trace_id IS NOT NULL AND o.trace_id <> '' AND o.trace_id <> 'system');
    ELSE
        keys := ARRAY(SELECT n.trace_id::text FROM new_rows n
                      WHERE n.trace_id IS NOT NULL AND n.trace_id <> '' AND n.trace_id <> 'system'
                      UNION
                      SELECT o.trace_id::text FROM old_rows o
                      WHERE o.trace_id IS NOT NULL AND o.trace_id <> '' AND o.trace_id <> 'system');
    END IF;
    IF cardinality(keys) > 0 THEN PERFORM queue_projection_backlog('trace_facts', keys); END IF;
    RETURN NULL;
END $$;
