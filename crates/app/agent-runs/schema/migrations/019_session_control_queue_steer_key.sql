-- A steer is queued for a device at most once per session: its message id is
-- the key its client sends again on a retry. A duplicate queued before the
-- key was unique is removed, keeping the first copy.
DELETE FROM session_control_queue q
USING session_control_queue first
WHERE q.command_kind = 'steer' AND first.command_kind = 'steer'
  AND q.context_id = first.context_id
  AND q.command ->> 'message_id' = first.command ->> 'message_id'
  AND (q.device_id, q.seq) > (first.device_id, first.seq);

CREATE UNIQUE INDEX IF NOT EXISTS uq_session_control_queue_steer
    ON session_control_queue(context_id, (command ->> 'message_id'))
    WHERE command_kind = 'steer';
