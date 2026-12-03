-- One row per consent the instance showed a signed-in person for a phone,
-- keyed by the SHA-256 of the consent request token the page's form carries
-- back. Allow stamps the SHA-256 of a one-time code and moves expires_at to
-- ten minutes from then; Deny stamps the decision only. The exchange locks
-- the row by the code's hash and stamps redeemed_at in the same transaction
-- that creates the phone's device row. No secret is stored.
CREATE TABLE IF NOT EXISTS relay_mobile_grants (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    request_hash    TEXT NOT NULL UNIQUE,
    code_hash       TEXT UNIQUE,
    code_challenge  TEXT NOT NULL CHECK (code_challenge ~ '^[A-Za-z0-9_-]{43}$'),
    state           TEXT NOT NULL,
    device_name     TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL,
    expires_at      TIMESTAMPTZ NOT NULL,
    decided_at      TIMESTAMPTZ,
    approved        BOOLEAN,
    redeemed_at     TIMESTAMPTZ,
    device_id       TEXT REFERENCES relay_devices(id) ON DELETE SET NULL,
    CHECK ((decided_at IS NULL) = (approved IS NULL)),
    CHECK (code_hash IS NULL OR approved)
);

CREATE INDEX IF NOT EXISTS idx_relay_mobile_grants_open
    ON relay_mobile_grants(user_id, expires_at) WHERE decided_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_relay_mobile_grants_expiry
    ON relay_mobile_grants(expires_at);
