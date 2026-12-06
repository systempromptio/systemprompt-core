-- A project-scoped fact is reachable only through its project key: topic
-- audiences, `everyone` included, widen group and org facts, never a
-- project's or a user's. `brain_scope_widens` is the one SQL statement of
-- the rule; `brain_fact_scope_keys` and `v_brain_working_set` call it, so
-- replacing it changes both. Every project-scoped fact is queued for the
-- `brain_fact_index` projection, whose refresh rewrites the fact's
-- working-set rows through `brain_fact_scope_keys` and so drops the rows a
-- topic audience added; the project's own row is kept. Until it does, reads
-- go through `v_brain_working_set`, which admits a project-scoped fact only
-- under its project key.
-- @cost: rows=0 measured=0.0s triggers=live

CREATE OR REPLACE FUNCTION brain_scope_widens(p_scope_level TEXT)
RETURNS BOOLEAN
LANGUAGE sql IMMUTABLE AS $$
    SELECT p_scope_level IN ('group', 'org')
$$;

INSERT INTO projection_backlog (projection, key)
SELECT 'brain_fact_index', id FROM brain_facts
WHERE scope_level = 'project'
ON CONFLICT DO NOTHING;
