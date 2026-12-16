-- Who issued an API key on an administrator's request: the administrator of
-- `POST /api/v1/admin/api-keys`, or the system admin for
-- `admin users api-key issue`. NULL for a key its own user or an in-process
-- issuer (a bridge sign-in, an agent run) created.

ALTER TABLE user_api_keys
    ADD COLUMN IF NOT EXISTS issued_by TEXT REFERENCES users(id) ON DELETE SET NULL;
