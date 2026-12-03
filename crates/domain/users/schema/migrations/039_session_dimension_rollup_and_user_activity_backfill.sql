-- @no-transaction
-- @cost: rows=200000 measured=1.6s triggers=live
-- Counts the sessions an upgraded database already holds into
-- session_dimension_rollup_hourly and records each user's latest session
-- activity in user_session_activity, in bounded batches that each commit.
--
-- Why: one transaction over the whole walk would hold every lock it took
-- until the end. Each rollup batch recounts one day of hours under the
-- counter's SHARE ROW EXCLUSIVE lock, so a session write waits at most for one
-- day's recount, and the write whose trigger waited is added after the
-- recount. Each activity batch recounts 1000 users by id. The triggers stay
-- live (`triggers=live`), so a session written during the walk is counted by
-- its trigger once, before or after its batch.
DO $$
DECLARE
    lo TIMESTAMPTZ;
    hi TIMESTAMPTZ;
    after_user_id TEXT := '';
BEGIN
    SELECT date_trunc('hour', MIN(started_at)), date_trunc('hour', MAX(started_at)) + INTERVAL '1 hour'
    INTO lo, hi
    FROM user_sessions
    WHERE is_human_traffic(is_bot, is_ai_crawler, is_scanner, is_behavioral_bot);
    WHILE lo < hi LOOP
        PERFORM session_dimension_rollup_recount(lo, lo + INTERVAL '1 day');
        COMMIT;
        lo := lo + INTERVAL '1 day';
    END LOOP;
    LOOP
        after_user_id := user_session_activity_recount(after_user_id, 1000);
        COMMIT;
        EXIT WHEN after_user_id IS NULL;
    END LOOP;
END
$$;
