-- A client may also answer a question, reply to a permission request and
-- answer a request a chat tool put on the session's desk; the queue carries
-- those to the device running the session as it carries steering.
ALTER TABLE session_control_queue
    DROP CONSTRAINT IF EXISTS session_control_queue_command_kind_check;
ALTER TABLE session_control_queue
    ADD CONSTRAINT session_control_queue_command_kind_check
    CHECK (command_kind IN ('steer', 'cancel', 'decided', 'answer', 'permit', 'desk')) NOT VALID;
ALTER TABLE session_control_queue
    VALIDATE CONSTRAINT session_control_queue_command_kind_check;
