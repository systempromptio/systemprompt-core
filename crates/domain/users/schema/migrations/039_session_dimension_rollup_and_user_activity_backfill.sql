-- Counts the sessions an upgraded database already holds into
-- session_dimension_rollup_hourly and stamps each user's latest session
-- activity: one sequential pass over user_sessions each, under ACCESS SHARE,
-- so session writes continue throughout.
--
-- Why: this runs in its own transaction, after migration 038 has committed
-- the triggers. A session written in between is counted once: the rebuild's
-- recount replaces the trigger's increment, and a trigger that fires during
-- the recount waits on the counter table's SHARE ROW EXCLUSIVE lock and adds
-- its session afterwards. The activity stamp only moves forward, so a trigger
-- and the rebuild agree on the latest value whichever runs last.
SELECT session_dimension_rollup_rebuild();
SELECT user_session_activity_rebuild();
