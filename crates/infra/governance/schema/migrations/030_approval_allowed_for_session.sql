-- A held call may be decided "allow for this session": the approval row
-- records 'allowed_for_session' and the session's grant is written to
-- session_tool_grants. The status CHECK is unnamed in 014's CREATE TABLE, so
-- it is located through the catalog rather than dropped by a guessed name.
--
-- The decider was already recorded (approver_id, approver_username,
-- decided_at, from 014); what was missing is that a person's decision must
-- name one. Every status a person sets now requires approver_id and
-- decided_at; 'expired' is set by the instance and requires only decided_at.
-- A decision is recorded with UPDATE ... WHERE status = 'pending', so the
-- first decision wins in the database. Both constraints are added NOT VALID
-- and validated after: every row written since 014 already satisfies them
-- (decide sets approver_id and decided_at, expire_due sets decided_at).
DO $$
DECLARE
    constraint_name TEXT;
BEGIN
    FOR constraint_name IN
        SELECT con.conname
        FROM pg_constraint con
        JOIN pg_class rel ON rel.oid = con.conrelid
        WHERE rel.relname = 'approval_requests'
          AND con.contype = 'c'
          AND pg_get_constraintdef(con.oid) LIKE '%status%'
          AND con.conname <> 'approval_decided_fields'
    LOOP
        EXECUTE format('ALTER TABLE approval_requests DROP CONSTRAINT %I', constraint_name);
    END LOOP;
END $$;

ALTER TABLE approval_requests
    ADD CONSTRAINT approval_requests_status_check
    CHECK (status IN ('pending', 'approved', 'denied', 'expired', 'allowed_for_session')) NOT VALID;

ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_requests_status_check;

ALTER TABLE approval_requests
    ADD CONSTRAINT approval_decider_recorded CHECK (
        status = 'pending'
        OR (status = 'expired' AND decided_at IS NOT NULL)
        OR (approver_id IS NOT NULL AND decided_at IS NOT NULL)
    ) NOT VALID;

ALTER TABLE approval_requests VALIDATE CONSTRAINT approval_decider_recorded;
