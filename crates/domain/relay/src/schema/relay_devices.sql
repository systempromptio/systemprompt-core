-- The devices that may hold a relay socket. A row holds its peer id (the
-- first 16 bytes of SHA-256 of the device's static X25519 key, as lowercase
-- hex), never the key itself, and a phone's credential only as its SHA-256.
-- A revoked row stays for the audit trail; the partial unique index lets the
-- same peer pair again after a revocation.
CREATE TABLE IF NOT EXISTS relay_devices (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind            TEXT NOT NULL CHECK (kind IN ('desktop', 'phone')),
    peer_id         TEXT NOT NULL CHECK (peer_id ~ '^[0-9a-f]{32}$'),
    name            TEXT NOT NULL DEFAULT '',
    credential_hash TEXT UNIQUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_seen_at    TIMESTAMPTZ,
    revoked_at      TIMESTAMPTZ,
    CHECK ((kind = 'phone') = (credential_hash IS NOT NULL))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_relay_devices_live_peer
    ON relay_devices(user_id, peer_id) WHERE revoked_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_relay_devices_revoked
    ON relay_devices(revoked_at) WHERE revoked_at IS NOT NULL;
