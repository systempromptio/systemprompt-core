-- An owner message is held at most once in a session's transcript: its id is
-- the key its client sends again on a retry.
CREATE UNIQUE INDEX IF NOT EXISTS uq_session_transcript_user_message
    ON session_transcript(context_id, message_id) WHERE role = 'user';
