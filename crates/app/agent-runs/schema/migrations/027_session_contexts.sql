-- A session's context is registered to its owner in `user_contexts` when its
-- record is created. This registers the sessions recorded before that: one
-- row of kind 'session' per record whose owner still exists, named for the
-- session's title or its agent. A context already registered is left as it
-- is.
INSERT INTO user_contexts (context_id, user_id, name, kind, created_at, updated_at)
SELECT r.context_id, r.user_id, COALESCE(r.title, r.agent_name), 'session',
       r.created_at, r.updated_at
FROM session_records r
JOIN users u ON u.id = r.user_id
ON CONFLICT (context_id) DO NOTHING;
