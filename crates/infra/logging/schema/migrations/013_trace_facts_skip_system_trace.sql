-- The `system` trace id is the sentinel for a log row that belongs to no
-- trace (an untraced gateway access record, platform telemetry). Its one
-- definition is `TraceId::system()` in crates/shared/identifiers/src/trace.rs;
-- the database crate's shared trigger (database migration 010) skips the same
-- string. Queuing it
-- made every such row rebuild one `trace_facts` row from every `system` log
-- row on each drain, so the logs trigger now never queues it
-- (schema/trace_facts_logs.sql, which this repeats). The scheduler filter of
-- migration 012 is kept. The queued key and the fact row the sentinel already
-- produced are dropped.
CREATE OR REPLACE FUNCTION queue_trace_facts_log_rows()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE keys TEXT[];
BEGIN
    IF TG_OP = 'INSERT' THEN
        keys := ARRAY(SELECT DISTINCT n.trace_id::text FROM new_rows n
                      WHERE n.trace_id IS NOT NULL AND n.trace_id <> '' AND n.trace_id <> 'system'
                        AND (n.client_id IS NULL OR n.client_id NOT LIKE 'system:scheduler:%'
                             OR n.level = 'ERROR'));
    ELSE
        keys := ARRAY(SELECT DISTINCT o.trace_id::text FROM old_rows o
                      WHERE o.trace_id IS NOT NULL AND o.trace_id <> '' AND o.trace_id <> 'system'
                        AND (o.client_id IS NULL OR o.client_id NOT LIKE 'system:scheduler:%'
                             OR o.level = 'ERROR'));
    END IF;
    IF cardinality(keys) > 0 THEN PERFORM queue_projection_backlog('trace_facts', keys); END IF;
    RETURN NULL;
END $$;

DELETE FROM projection_backlog WHERE projection = 'trace_facts' AND key = 'system';

DELETE FROM trace_facts WHERE trace_id = 'system';
