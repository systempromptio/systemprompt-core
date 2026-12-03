-- One row per pairing token, kept only as its SHA-256. A claim locks the row
-- it finds by that hash and stamps claimed_at in the same transaction, so a
-- token is redeemed at most once.
CREATE TABLE IF NOT EXISTS relay_pairings (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash  TEXT NOT NULL UNIQUE,
    created_at  TIMESTAMPTZ NOT NULL,
    expires_at  TIMESTAMPTZ NOT NULL,
    claimed_at  TIMESTAMPTZ,
    device_id   TEXT REFERENCES relay_devices(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_relay_pairings_open
    ON relay_pairings(user_id, expires_at) WHERE claimed_at IS NULL;
