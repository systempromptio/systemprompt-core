-- First-party web clients (services/identity/*.yaml `kind: first_party_web`).
-- `oauth_clients.first_party_web` is set only by the identity plane for a
-- declared client; the issuer honours it only while `declared_source` is set,
-- and a code grant for such a client mints a browser session.
-- A constant default is a catalog-only change. Same DDL as
-- schema/oauth_clients.sql.
ALTER TABLE oauth_clients
    ADD COLUMN IF NOT EXISTS first_party_web BOOLEAN NOT NULL DEFAULT false;
